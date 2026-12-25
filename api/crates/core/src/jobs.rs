//! Queue messages and what to do when one fails.

use crate::{Cell, Error, Fault, Result};
use serde::{Deserialize, Serialize};

/// Work for the jobs Worker. One message each, because a panic takes down everything in its batch, and safe to
/// run twice, because queues deliver at least once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Job {
    /// Something only the region understands.
    Region {
        region: String,
        job: serde_json::Value,
    },
    RefreshOutlook {
        cell: Cell,
    },
    /// Looks again at every moment that is due.
    CheckMoments,
    /// Deletes what is past its date.
    Tidy,
    /// Deletes every stored WeatherNext 3 value and every stored blend that has one in it.
    PurgeWeatherNext,
}

/// What to tell the queue about one message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    Ack,
    Retry { delay_secs: u32 },
}

const HOUR: u32 = 3_600;

/// Errors that cannot fix themselves are not retried. `attempts` starts at 1.
pub fn disposition(outcome: &Result<()>, attempts: u32) -> Disposition {
    let backoff = 30_u32.saturating_mul(2_u32.saturating_pow(attempts.saturating_sub(1))).min(HOUR);
    match outcome {
        Ok(())
        | Err(
            Error::InvalidInput(_)
            | Error::NotFound
            | Error::NotCovered
            | Error::Unauthorized
            | Error::LimitReached(_)
            | Error::PatchOutdated,
        ) => Disposition::Ack,
        Err(
            Error::RateLimited { retry_after_secs }
            | Error::Busy { retry_after_secs }
            | Error::OverBudget { retry_after_secs, .. }
            | Error::Upstream { fault: Fault::Limited { retry_after_secs: Some(retry_after_secs) }, .. },
        ) => Disposition::Retry { delay_secs: (*retry_after_secs).clamp(backoff, 12 * HOUR) },
        Err(Error::Upstream { .. } | Error::Storage(_) | Error::Internal(_)) => {
            Disposition::Retry { delay_secs: backoff }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_errors_back_off_and_hopeless_ones_stop() {
        let down = Err(Error::Storage("down"));
        let delays = [0, 1, 2, 3, 40].map(|n| disposition(&down, n));
        assert_eq!(delays, [30, 30, 60, 120, 3600].map(|delay_secs| Disposition::Retry { delay_secs }));
        assert_eq!(disposition(&Ok(()), 1), Disposition::Ack);
        assert_eq!(disposition(&Err(Error::InvalidInput("no")), 1), Disposition::Ack);
    }

    #[test]
    fn a_providers_wait_is_respected() {
        let limited = |secs| Err(Error::upstream("x", Fault::Limited { retry_after_secs: Some(secs) }));
        assert_eq!(disposition(&limited(600), 1), Disposition::Retry { delay_secs: 600 });
        assert_eq!(disposition(&limited(0), 1), Disposition::Retry { delay_secs: 30 });
    }

    #[test]
    fn unknown_jobs_do_not_parse() {
        assert!(serde_json::from_str::<Job>(r#"{"kind":"refresh_outlook","cell":"51.48,0.00"}"#).is_ok());
        assert!(serde_json::from_str::<Job>(r#"{"kind":"refresh_outlook","cell":"51.4779,0"}"#).is_err());
        assert!(serde_json::from_str::<Job>(r#"{"kind":"explode"}"#).is_err());
    }
}
