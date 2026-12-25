//! Official warnings. Until the Met Office gives us a key, we say that nobody checked and link to their page.

use sl_core::{Cell, Ports, Result, UnixTime, WarningStatus, Warnings};

const OFFICIAL_PAGE: &str = "https://weather.metoffice.gov.uk/warnings-and-advice/uk-warnings";

pub async fn check(_ports: &Ports, _cell: Cell, _now: UnixTime) -> Result<Warnings> {
    Ok(Warnings {
        status: WarningStatus::NotConfigured,
        checked_at: None,
        url: OFFICIAL_PAGE.to_owned(),
        active: Vec::new(),
    })
}
