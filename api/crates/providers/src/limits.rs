use serde::{Deserialize, Serialize};

use crate::error::{LimitScope, LimitedBy, ProviderError};
use crate::http::HttpResponse;

const MINUTE: i64 = 60;
const HOUR: i64 = 3_600;
const DAY: i64 = 86_400;

/// The five `X-RateLimit-*` headers plus `Retry-After`. Any of them can be missing.
///
/// Open-Meteo reports only one counter per response, and consecutive responses can come from
/// different counters, so `remaining` is a hint and our own ledger is the budget.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RateHeaders {
    pub cost: Option<f64>,
    pub limit: Option<f64>,
    pub remaining: Option<f64>,
    /// Unix seconds.
    pub reset_at: Option<i64>,
    pub window_secs: Option<i64>,
    pub retry_after_secs: Option<i64>,
}

impl RateHeaders {
    pub fn read(response: &HttpResponse) -> Self {
        let number = |name: &str| {
            let v: f64 = response.header(name)?.trim().parse().ok()?;
            (v.is_finite() && (0.0..1e12).contains(&v)).then_some(v)
        };
        let whole = |name: &str| number(name).map(|v| v as i64);
        Self {
            cost: number("x-ratelimit-cost"),
            limit: number("x-ratelimit-limit"),
            remaining: number("x-ratelimit-remaining"),
            reset_at: whole("x-ratelimit-reset"),
            window_secs: whole("x-ratelimit-window"),
            retry_after_secs: whole("retry-after"),
        }
    }

    fn scope(&self) -> Option<LimitScope> {
        let window = self.window_secs?;
        Some(if window <= MINUTE {
            LimitScope::Minute
        } else if window <= HOUR {
            LimitScope::Hour
        } else {
            LimitScope::Day
        })
    }
}

/// How much we allow ourselves, in Open-Meteo's billing units. Set these below the published
/// limits: the free limits are counted per IP address and Workers share theirs with strangers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Caps {
    pub minute: f64,
    pub hour: f64,
    pub day: f64,
}

impl Caps {
    /// Half of the free limits (600, 5,000 and 10,000).
    pub const FREE: Self = Self { minute: 300.0, hour: 2_500.0, day: 5_000.0 };
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
struct Window {
    started: i64,
    spent: f64,
}

/// Spending ledger and back-off for one host. Keep one per host, in one place (a Durable Object),
/// and save it after every call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Throttle {
    caps: Caps,
    minute: Window,
    hour: Window,
    day: Window,
    blocked_until: i64,
    blocked_scope: LimitScope,
    strikes: u8,
}

impl Throttle {
    pub fn new(caps: Caps) -> Self {
        Self {
            caps,
            minute: Window::default(),
            hour: Window::default(),
            day: Window::default(),
            blocked_until: i64::MIN,
            blocked_scope: LimitScope::Minute,
            strikes: 0,
        }
    }

    pub fn blocked_until(&self) -> Option<i64> {
        (self.blocked_until > i64::MIN).then_some(self.blocked_until)
    }

    /// Billing units spent in the current UTC day, by our own count.
    pub fn spent_today(&self, now: i64) -> f64 {
        if self.day.started == window_start(now, DAY) { self.day.spent } else { 0.0 }
    }

    /// Reserves `cost` or says when to come back.
    pub fn admit(&mut self, cost: f64, now: i64) -> Result<(), ProviderError> {
        if now < self.blocked_until {
            return Err(ProviderError::RateLimited {
                scope: self.blocked_scope,
                by: LimitedBy::Provider,
                retry_at: self.blocked_until,
            });
        }
        let windows = [
            (&mut self.minute, MINUTE, self.caps.minute, LimitScope::Minute),
            (&mut self.hour, HOUR, self.caps.hour, LimitScope::Hour),
            (&mut self.day, DAY, self.caps.day, LimitScope::Day),
        ];
        let mut full: Option<(LimitScope, i64)> = None;
        for (window, length, cap, scope) in windows {
            // Written so that a NaN cost or cap is refused too.
            if !(cost >= 0.0 && cost <= cap) {
                return Err(ProviderError::TooCostly { cost, scope, cap });
            }
            let start = window_start(now, length);
            if window.started != start {
                *window = Window { started: start, spent: 0.0 };
            }
            if window.spent + cost > cap {
                full = Some((scope, start.saturating_add(length)));
            }
        }
        if let Some((scope, retry_at)) = full {
            return Err(ProviderError::RateLimited { scope, by: LimitedBy::OwnBudget, retry_at });
        }
        for window in [&mut self.minute, &mut self.hour, &mut self.day] {
            window.spent += cost;
        }
        Ok(())
    }

    /// The provider answered normally. Books the real price and slows down near the limit.
    pub fn answered(&mut self, estimate: f64, rate: &RateHeaders, now: i64) {
        self.strikes = 0;
        let extra = rate.cost.map_or(0.0, |actual| (actual - estimate).max(0.0));
        for window in [&mut self.minute, &mut self.hour, &mut self.day] {
            window.spent += extra;
        }
        if let (Some(left), Some(limit), Some(reset)) = (rate.remaining, rate.limit, rate.reset_at)
            && left < limit * 0.05
        {
            // Others may be using this address up. Leave the rest alone for a while, but look
            // again within 15 minutes, because the next call can hit a different counter.
            self.block(reset.min(now.saturating_add(900)), rate.scope().unwrap_or(LimitScope::Minute));
        }
    }

    /// The provider answered 429. Returns the error to hand on.
    pub fn refused(&mut self, rate: &RateHeaders, reason: &str, now: i64) -> ProviderError {
        self.strikes = self.strikes.saturating_add(1);
        let scope = scope_of(reason).or(rate.scope()).unwrap_or(LimitScope::Minute);
        let to_reset = rate.reset_at.map_or(0, |r| r.saturating_sub(now));
        // What the provider asks for. The daily refusal says "Retry-After: <seconds to midnight>".
        let asked = to_reset.max(rate.retry_after_secs.unwrap_or(0));
        let wait = match scope {
            LimitScope::Minute => self.back_off(MINUTE, 900).max(asked.min(DAY)),
            LimitScope::Hour => self.back_off(900, HOUR).max(asked.min(DAY)),
            // If we used the day up, wait for the reset. If we are well inside our own budget, the
            // strangers on this address used it up, and our next call may leave from another one:
            // look again after 30 minutes, then ever more rarely.
            LimitScope::Day => {
                let asked = if asked > 0 { asked.min(DAY) } else { DAY };
                let ours = self.spent_today(now) * 2.0 >= self.caps.day;
                if ours { asked } else { self.back_off(1_800, 4 * HOUR).min(asked) }
            }
        };
        self.block(now.saturating_add(wait), scope);
        ProviderError::RateLimited { scope, by: LimitedBy::Provider, retry_at: self.blocked_until }
    }

    /// The provider could not be reached or answered 5xx.
    pub fn failed(&mut self, now: i64) {
        self.strikes = self.strikes.saturating_add(1);
        let wait = self.back_off(30, 1_800);
        self.block(now.saturating_add(wait), LimitScope::Minute);
    }

    fn back_off(&self, base: i64, cap: i64) -> i64 {
        let doublings = u32::from(self.strikes.saturating_sub(1)).min(16);
        base.saturating_mul(1_i64 << doublings).min(cap)
    }

    fn block(&mut self, until: i64, scope: LimitScope) {
        if until > self.blocked_until {
            self.blocked_until = until;
            self.blocked_scope = scope;
        }
    }
}

fn window_start(now: i64, length: i64) -> i64 {
    now.saturating_sub(now.rem_euclid(length))
}

fn scope_of(reason: &str) -> Option<LimitScope> {
    let reason = reason.to_ascii_lowercase();
    [("minut", LimitScope::Minute), ("hour", LimitScope::Hour), ("dai", LimitScope::Day)]
        .into_iter()
        .find_map(|(word, scope)| reason.contains(word).then_some(scope))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const NOW: i64 = 1_798_192_000;

    fn response(headers: &[(&str, &str)]) -> HttpResponse {
        HttpResponse {
            status: 429,
            headers: headers.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
            body: Vec::new(),
        }
    }

    #[test]
    fn reads_recorded_headers_in_any_case() {
        let r = RateHeaders::read(&response(&[
            ("X-RateLimit-Cost", "1.0"),
            ("x-ratelimit-limit", "10000.0"),
            ("X-RATELIMIT-REMAINING", "446.83594"),
            ("X-RateLimit-Reset", "1798243252"),
            ("X-RateLimit-Window", "86400"),
        ]));
        assert_eq!(r.cost, Some(1.0));
        assert_eq!(r.remaining, Some(446.83594));
        assert_eq!(r.reset_at, Some(1_798_243_252));
        assert_eq!(r.scope(), Some(LimitScope::Day));
    }

    #[test]
    fn a_daily_refusal_probes_before_midnight_but_not_at_once() {
        let mut t = Throttle::new(Caps::FREE);
        let rate = RateHeaders { reset_at: Some(NOW + 50_000), window_secs: Some(DAY), ..Default::default() };
        let reason = "Daily API request limit exceeded. Please try again tomorrow.";
        let waits: Vec<i64> = (0..5)
            .map(|_| match t.refused(&rate, reason, NOW) {
                ProviderError::RateLimited { scope: LimitScope::Day, retry_at, .. } => retry_at - NOW,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(waits, [1_800, 3_600, 7_200, 14_400, 14_400]);
    }

    #[test]
    fn a_daily_refusal_we_caused_waits_for_the_reset() {
        let mut t = Throttle::new(Caps { minute: 600.0, hour: 600.0, day: 600.0 });
        t.admit(300.0, NOW).unwrap();
        let rate = RateHeaders { retry_after_secs: Some(49_628), ..Default::default() };
        t.refused(&rate, "Daily API request limit exceeded. Please try again tomorrow.", NOW);
        assert_eq!(t.blocked_until(), Some(NOW + 49_628));
    }

    #[test]
    fn a_minute_refusal_waits_as_long_as_asked() {
        let mut t = Throttle::new(Caps::FREE);
        t.refused(
            &RateHeaders { retry_after_secs: Some(200), window_secs: Some(60), ..Default::default() },
            "",
            NOW,
        );
        assert_eq!(t.blocked_until(), Some(NOW + 200));
    }

    #[test]
    fn a_nearly_empty_counter_pauses_us() {
        let mut t = Throttle::new(Caps::FREE);
        t.admit(1.0, NOW).unwrap();
        let rate = RateHeaders {
            cost: Some(1.0),
            limit: Some(10_000.0),
            remaining: Some(446.8),
            reset_at: Some(NOW + 50_000),
            window_secs: Some(DAY),
            retry_after_secs: None,
        };
        t.answered(1.0, &rate, NOW);
        assert_eq!(t.blocked_until(), Some(NOW + 900));
        assert!(t.admit(1.0, NOW + 899).is_err());
        assert!(t.admit(1.0, NOW + 900).is_ok());
    }

    #[test]
    fn a_dearer_answer_than_expected_is_booked() {
        let mut t = Throttle::new(Caps::FREE);
        t.admit(2.0, NOW).unwrap();
        t.answered(2.0, &RateHeaders { cost: Some(5.0), ..Default::default() }, NOW);
        assert_eq!(t.spent_today(NOW), 5.0);
        assert_eq!(t.spent_today(NOW + DAY), 0.0);
    }

    #[test]
    fn an_impossible_request_is_an_error_not_a_wait() {
        let mut t = Throttle::new(Caps::FREE);
        assert!(matches!(t.admit(301.0, NOW), Err(ProviderError::TooCostly { .. })));
        assert!(matches!(t.admit(f64::NAN, NOW), Err(ProviderError::TooCostly { .. })));
        assert!(matches!(t.admit(-1.0, NOW), Err(ProviderError::TooCostly { .. })));
    }

    proptest! {
        /// Whatever the traffic, no clock minute, hour or day goes over its cap.
        #[test]
        fn never_over_budget(calls in proptest::collection::vec((0i64..400, 0.0f64..60.0), 1..300)) {
            let caps = Caps { minute: 100.0, hour: 700.0, day: 900.0 };
            let mut t = Throttle::new(caps);
            let mut now = NOW;
            let mut spent = std::collections::HashMap::<(i64, i64), f64>::new();
            for (gap, cost) in calls {
                now += gap;
                match t.admit(cost, now) {
                    Ok(()) => for len in [MINUTE, HOUR, DAY] {
                        *spent.entry((len, now.div_euclid(len))).or_default() += cost;
                    },
                    Err(ProviderError::RateLimited { retry_at, by: LimitedBy::OwnBudget, .. }) =>
                        prop_assert!(retry_at > now && retry_at <= now + DAY),
                    Err(e) => return Err(TestCaseError::fail(format!("{e:?}"))),
                }
            }
            for ((len, _), total) in spent {
                let cap = match len { MINUTE => caps.minute, HOUR => caps.hour, _ => caps.day };
                prop_assert!(total <= cap + 1e-6);
            }
        }

        /// After any refusal we wait, never past a day, and nothing is admitted meanwhile.
        #[test]
        fn a_refusal_always_blocks(
            strikes in 1usize..40, reset in proptest::option::of(-10i64..200_000),
            window in proptest::option::of(prop_oneof![Just(60i64), Just(3600), Just(86400)]),
            retry in proptest::option::of(0i64..1_000_000),
            reason in "(|Minutely|Hourly API|Daily API request|.*)",
        ) {
            let mut t = Throttle::new(Caps::FREE);
            let rate = RateHeaders { reset_at: reset.map(|r| NOW + r), window_secs: window, retry_after_secs: retry, ..Default::default() };
            for _ in 0..strikes {
                t.refused(&rate, &reason, NOW);
            }
            let until = t.blocked_until().unwrap();
            prop_assert!(until > NOW && until <= NOW + DAY);
            prop_assert!(t.admit(1.0, until - 1).is_err());
            prop_assert!(t.admit(1.0, until).is_ok());
        }

        #[test]
        fn hostile_headers_never_panic(v in ".*", now: i64) {
            let r = RateHeaders::read(&response(&[
                ("x-ratelimit-cost", &v), ("x-ratelimit-reset", &v), ("x-ratelimit-window", &v),
                ("retry-after", &v), ("x-ratelimit-remaining", &v), ("x-ratelimit-limit", &v),
            ]));
            let mut t = Throttle::new(Caps::FREE);
            let _ = t.admit(1.0, now);
            t.answered(1.0, &r, now);
            t.refused(&r, &v, now);
            t.failed(now);
        }
    }
}
