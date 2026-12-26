//! Official warnings. Until the Met Office gives us a key, we say that they have them and link to their page.

use sl_core::{Cell, Ports, UnixTime, WarningStatus, Warnings};

pub async fn check(_ports: &Ports, _cell: Cell, _now: UnixTime) -> Warnings {
    Warnings {
        status: WarningStatus::NotConfigured,
        checked_at: None,
        url: crate::INFO.warnings_url.to_owned(),
        issuer: "Met Office".into(),
        active: Vec::new(),
        active_until: None,
        sources: Vec::new(),
    }
}
