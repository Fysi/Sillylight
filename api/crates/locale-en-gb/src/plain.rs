//! The fact and nothing else.

use crate::{
    numbers::{
        amount, calls, chance, compass, count, degrees, hours, is_likely, likely, metres, mph, rained,
        versions,
    },
    when::When,
};
use sl_core::{Chance, Input, RainEvent, Say, say::Context};

/// One short sentence for each fact.
///
/// Wind and cold come without their chance, and are raised long before they are likely. Their words say "could",
/// which is true of any chance.
pub fn sentence(say: &Say, ctx: &Context<'_>) -> String {
    let when = When::new(ctx);
    match *say {
        Say::Dry { until } => format!("Dry until {}.", when.about(until)),
        Say::RainLikely { starts, chance: c } => {
            format!("Rain is likely, with {}, starting {}.", chance(c), when.loosely(starts))
        }
        Say::RainPossible { starts, chance: c } => {
            format!("Rain is possible, with {}, starting {}.", chance(c), when.loosely(starts))
        }
        Say::Showers { window, chance: c } => {
            let are = if is_likely(c) { "on and off" } else { "are possible" };
            format!("Showers {are} {}, with {} of rain.", when.during(window), chance(c))
        }
        Say::WetAllDay { day, chance: c } => {
            format!("Wet {}, with {} of rain.", when.all_of(day), chance(c))
        }
        Say::RainEasing { ends } => format!("The rain should ease off {}.", when.loosely(ends)),
        Say::HeavyRain { window, chance: c } => {
            format!("There is {} of heavy rain {}.", chance_or_risk(c), when.during(window))
        }
        Say::Snow { window, chance: c } => {
            format!("Snow is {} {}, with {}.", likely(c), when.during(window), chance(c))
        }
        Say::Thunder { window, chance: c } => {
            format!("Thunder and lightning are {} {}, with {}.", likely(c), when.during(window), chance(c))
        }
        Say::StrongWind { gust_ms, peak } => {
            let speed = mph(gust_ms).map(|mph| format!(" of around {mph}mph")).unwrap_or_default();
            format!("There could be strong gusts{speed}, at their worst at {}.", when.about(peak))
        }
        Say::Fog { window, chance: c } => {
            format!("There is {} of fog {}.", chance_or_risk(c), when.during(window))
        }
        Say::Ice { night, chance: c } => {
            // Nobody knows here whether the ground is wet, so the chance is not one of ice.
            let freezes =
                format!("There is {} the ground freezes {}", chance(c), when.afternoon_or_night(night));
            format!("{freezes}, which turns wet roads and pavements icy.")
        }
        Say::Heat { high_c, day } => format!("Hot {}, reaching {}°C.", when.day(day), degrees(high_c)),
        Say::Cold { feels_c, day } => {
            format!("It could feel as cold as {}°C {}.", degrees(feels_c), when.day(day))
        }
        Say::WarningInForce => "There is an official weather warning here, so read that first.".into(),
        Say::NoForecast => "We have no forecast for here right now.".into(),

        Say::Temperatures { low_c, high_c, day } if low_c == high_c => {
            format!("About {}°C {}.", degrees(low_c), when.all_of(day))
        }
        Say::Temperatures { low_c, high_c, day } => {
            format!("Between {} and {}°C {}.", degrees(low_c), degrees(high_c), when.rest_of(day))
        }
        Say::TrackRecord { chance: c, happened, of } => match rained(happened, of) {
            Some(rained) => format!("When we said about {}%, it {rained}.", c.percent()),
            None => format!("We have not checked any calls of about {}% yet.", c.percent()),
        },
        Say::Disagreement { forecast, outlook, window } => format!(
            "We put {} of rain at {}% {}, but a second opinion says {}%.",
            // Not the amount that the headline is about, which can have quite another chance for the same hours.
            amount(RainEvent::SIX_HOURS),
            forecast.percent(),
            when.through(window),
            outlook.percent()
        ),
        Say::OldForecast { hours: 0 } => "This forecast is less than an hour old.".into(),
        Say::OldForecast { hours: 1 } => "This forecast is an hour old.".into(),
        Say::OldForecast { hours } => format!("This forecast is {} hours old.", count(hours)),
        Say::Uncalibrated => "This is a backup forecast, not yet corrected for its usual mistakes.".into(),
        Say::Missing { input } => missing(input).into(),
        Say::WarningsUnchecked => {
            "We could not check for official weather warnings, so please look for yourself.".into()
        }
        Say::NoWarningsSource { ref issuer } => {
            format!("We do not have the official {issuer} weather warnings, so please check those as well.")
        }

        Say::WashingOut { hang, dry_in_h } => {
            let time = hours(dry_in_h).map(|h| format!(" in about {h}")).unwrap_or_default();
            format!("Washing hung out {} should dry{time}.", when.through(hang))
        }
        Say::WashingSlow { hang, dry_in_h } => {
            let time = hours(dry_in_h).map(|h| format!(", in about {h}")).unwrap_or_default();
            format!("Washing hung out {} will dry slowly{time}.", when.through(hang))
        }
        Say::WashingIndoors => "The washing is better off indoors.".into(),
        Say::WindscreenMaybe { morning, chance: c } => {
            let morning = when.morning(morning);
            let chance = chance(c);
            format!(
                "There is {chance} of ice on the windscreen {morning}, which says nothing about the roads."
            )
        }
        Say::WindscreenIcy { morning, chance: c } => {
            let morning = when.morning(morning);
            format!("Expect ice on the windscreen {morning}, with {}, and roads may be icy too.", chance(c))
        }
        Say::DriestHour { window, chance: c } => {
            format!("It is as dry as it gets {}, with {} of rain.", when.between(window), chance(c))
        }
        Say::NoDryHour { least_bad, chance: c } => {
            format!("No hour looks dry: the best is {}, with {} of rain.", when.between(least_bad), chance(c))
        }

        Say::RainbowNow { bearing_deg, top_deg, radar_at } => format!(
            "Possible rainbow {}, going by radar at {}.",
            where_to_look(bearing_deg, top_deg),
            when.clock(radar_at)
        ),
        Say::RainbowUnlikely => "A rainbow is unlikely right now.".into(),
        Say::SunsetGood { at } => format!("Sunset is at {} and could be a colourful one.", when.at(at)),
        Say::SunsetFair { at } => format!("Sunset is at {}, with some colour possible.", when.at(at)),
        Say::SunsetGrey { at } => format!("Sunset is at {}, probably behind cloud.", when.at(at)),
        Say::FirstFrost { night, chance: c } => {
            format!(
                "The first frost of the season is {} {}, with {}.",
                likely(c),
                when.night(night),
                chance(c)
            )
        }

        Say::MomentTooFar { answer_from } => {
            format!("Too far ahead to call: our first real look is {}.", when.day(answer_from))
        }
        Say::MomentCount { dry, of, covers } => match versions(dry, of, "stays dry", "stay dry") {
            Some(count) => format!("{} {}.", capital(&count), when.through(covers)),
            None => "We have no versions to count yet.".into(),
        },
        Say::MomentSettled { dry, dry_versions, of } => {
            let agreed = agreement(dry, dry_versions, of);
            format!("The forecast has settled on {}{agreed}.", if dry { "dry" } else { "rain" })
        }
        Say::MomentFlipped { dry, dry_versions, of } => {
            let agreed = agreement(dry, dry_versions, of);
            format!(
                "The forecast has changed its mind and now leans towards {}{agreed}.",
                if dry { "dry" } else { "rain" }
            )
        }
        Say::MomentTossUp { dry_versions, of } => match versions(dry_versions, of, "stays dry", "stay dry") {
            Some(count) => format!("Too close to call: {count}."),
            None => "Too close to call: it could be dry or wet.".into(),
        },
        Say::MomentFinal { dry } => format!("This is our final answer: {} of staying dry.", chance(dry)),
        Say::MomentChance { dry } => format!("There is {} of staying dry.", chance(dry)),
        Say::MomentCollecting => "We are still collecting the different versions of the forecast.".into(),

        Say::Score { right, of, undecided } => match calls(right, of, undecided) {
            Some(calls) => format!("We got {calls}."),
            None => "We have not checked any firm calls here yet.".into(),
        },
        Say::TooEarlyToScore { right, of, undecided } => match calls(right, of, undecided) {
            Some(calls) => format!("Too early to score us: so far we have got {calls}."),
            None => "Too early to score us: no firm calls have been checked yet.".into(),
        },
        Say::WorstMiss { day, chance: c, event, rained, replayed } => {
            let it = if rained { "rained" } else { "stayed dry" };
            let (day, chance) = (when.day(day), chance(c));
            // Without an amount, everybody takes it for the chance that the forecast showed.
            let is_usual = event.min_mm_e2 == RainEvent::HOURLY.min_mm_e2;
            let rain = if is_usual { "rain".into() } else { format!("{} of rain", amount(event)) };
            if replayed {
                format!(
                    "The worst miss, replayed from the archive: {day} the forecast gave {rain} {chance}, and it {it}."
                )
            } else {
                format!("Our worst miss: {day} we gave {rain} {chance}, and it {it}.")
            }
        }
        Say::NoMisses { days: 0 } => "We have not checked any days here yet.".into(),
        Say::NoMisses { days: 1 } => "No misses in the one day we have checked.".into(),
        Say::NoMisses { days } => format!("No misses in the {} days we have checked.", count(days)),

        Say::SunToday { window } => {
            format!("This spot gets sun {}, if the clouds allow.", when.through(window))
        }
        Say::NoSunOn { day } => format!("This spot gets no direct sun {}.", when.day(day)),
        Say::SunReturns { earliest, latest } => {
            format!("Direct sun should come back to this spot {}.", when.dates(earliest, latest))
        }
        Say::SunLeaves { earliest, latest } => {
            format!("Direct sun should leave this spot for the winter {}.", when.dates(earliest, latest))
        }
        Say::SunNeverLeaves => {
            "This spot can get direct sun every day of the year, clouds permitting.".into()
        }
        Say::NoDirectSun => "This spot gets no direct sun on any day of the year.".into(),
        Say::BestSeat { window } => {
            format!("The sunniest place for a chair has sun {}, if the clouds allow.", when.through(window))
        }
        Say::ScanHasGaps { coverage_pct } => format!(
            "The scan covers only {}% of the view from here, so the real sun hours may be shorter.",
            coverage_pct.min(100)
        ),
        Say::Overhead { height_m } => {
            let height = metres(height_m).map(|m| format!(" about {m} up")).unwrap_or_default();
            format!("The scan saw something{height} over this spot: a roof, a tree or a parked van.")
        }
    }
}

/// Where the input is what would show a hazard, the words say that nobody can rule it out.
const fn missing(input: Input) -> &'static str {
    match input {
        Input::Temperature => "We do not have the temperature right now, so we cannot rule ice or heat out.",
        Input::FeelsLike => {
            "We do not have the feels-like temperature right now, so we cannot rule harsh cold or heat out."
        }
        Input::Rain => "We do not have the rain forecast right now, so we cannot rule rain out.",
        Input::Snow => "We do not have the snow forecast right now, so we cannot rule snow out.",
        Input::Lightning => {
            "We do not have the lightning forecast right now, so we cannot rule lightning out."
        }
        Input::Wind => "We do not have the wind forecast right now, so we cannot rule strong wind out.",
        Input::Gusts => "We do not have the gust forecast right now, so we cannot rule strong gusts out.",
        Input::WindDirection => "We do not have the wind direction right now.",
        Input::Humidity => "We do not have the humidity right now.",
        Input::Cloud => "We do not have the cloud forecast right now.",
        Input::Visibility => "We do not have the visibility forecast right now, so we cannot rule fog out.",
        Input::Pressure => "We do not have the air pressure right now.",
        Input::Uv => "We do not have the UV forecast right now.",
        Input::Radiation => "We do not have the sunshine forecast right now.",
        Input::Radar => "We do not have the rain radar right now.",
        Input::Warnings => {
            "We do not have the official weather warnings right now, so please look for yourself."
        }
        Input::Outlook => "We do not have the longer outlook right now.",
        Input::Versions => "We do not have the different versions of the forecast right now.",
        Input::Patch => "We do not have a scan of your own spot.",
    }
}

/// "a 35% chance", or "a risk" when nobody said how likely it is.
fn chance_or_risk(c: Option<Chance>) -> String {
    c.map_or_else(|| "a risk".into(), chance)
}

/// ": 17 of 18 versions agree". Empty when there are none to count.
fn agreement(dry: bool, dry_versions: u32, of: u32) -> String {
    let agree = if dry { dry_versions } else { of.saturating_sub(dry_versions) };
    versions(agree, of, "agrees", "agree").map(|count| format!(": {count}")).unwrap_or_default()
}

/// "low in the north-east", "in the west, about a third of the way up the sky". Straight up is 90 degrees.
fn where_to_look(bearing_deg: f32, top_deg: f32) -> String {
    let direction = match compass(bearing_deg) {
        Some(point) => format!("in the {point}"),
        // True of every rainbow.
        None => "opposite the sun".into(),
    };
    match top_deg {
        t if t < 15.0 => format!("low {direction}"),
        t if t < 26.0 => format!("{direction}, about a quarter of the way up the sky"),
        t if t < 37.0 => format!("{direction}, about a third of the way up the sky"),
        t if t >= 37.0 => format!("{direction}, nearly halfway up the sky"),
        _ => direction,
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}
