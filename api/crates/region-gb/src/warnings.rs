//! Official warnings. Until the Met Office gives us a key, we say that nobody checked and link to their page.

use sl_core::{Cell, Ports, UnixTime, WarningStatus, Warnings};

const OFFICIAL_PAGE: &str = "https://weather.metoffice.gov.uk/warnings-and-advice/uk-warnings";

pub async fn check(_ports: &Ports, _cell: Cell, _now: UnixTime) -> Warnings {
    Warnings {
        status: WarningStatus::NotConfigured,
        checked_at: None,
        url: OFFICIAL_PAGE.to_owned(),
        active: Vec::new(),
        active_until: None,
        sources: Vec::new(),
    }
}
