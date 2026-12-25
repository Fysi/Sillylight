//! Every way that making a patch can end without one.

use sl_core::{Error, Fault, Result, Scan};

/// How long to wait when a publisher does not answer and does not say.
const PUBLISHER_RETRY_SECS: u32 = 60;

#[derive(Debug, PartialEq)]
pub enum Stop {
    NotCovered,
    /// Being copied.
    Preparing {
        retry_after_secs: u32,
    },
    /// The publisher failed us a moment ago.
    Busy {
        retry_after_secs: u32,
    },
    Failed(Error),
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        match error {
            Error::NotCovered => Self::NotCovered,
            error => Self::Failed(error),
        }
    }
}

impl Stop {
    /// A publisher that is down is an answer, not an error: the patch stays pending.
    pub fn into_scan<T>(self) -> Result<Scan<T>> {
        match self {
            Self::NotCovered => Ok(Scan::NotCovered),
            Self::Preparing { retry_after_secs } => Ok(Scan::Preparing { retry_after_secs }),
            Self::Busy { retry_after_secs } => Ok(Scan::Busy { retry_after_secs }),
            Self::Failed(Error::Upstream { fault, .. }) if is_down(fault) => {
                let asked =
                    if let Fault::Limited { retry_after_secs } = fault { retry_after_secs } else { None };
                Ok(Scan::Busy { retry_after_secs: asked.unwrap_or(PUBLISHER_RETRY_SECS) })
            }
            Self::Failed(error) => Err(error),
        }
    }
}

fn is_down(fault: Fault) -> bool {
    matches!(fault, Fault::Timeout | Fault::Network | Fault::Status(_) | Fault::Limited { .. })
}
