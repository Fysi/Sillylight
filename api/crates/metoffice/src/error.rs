use sl_core::Fault;

/// Everything that can go wrong while reading Met Office data. Texts are fixed, so any of them may be logged.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum Error {
    /// The data ends before the structure it describes.
    #[error("{what} is truncated")]
    Truncated { what: &'static str },
    /// The bytes contradict the format.
    #[error("corrupt {what}")]
    Corrupt { what: &'static str },
    /// Valid data that uses a feature this reader does not implement.
    #[error("unsupported: {what}")]
    Unsupported { what: &'static str },
    /// An object, dataset, attribute or level that must be there is not.
    #[error("missing {0}")]
    Missing(&'static str),
    /// It can be read, but no real measurement looks like this.
    #[error("implausible {0}")]
    Implausible(&'static str),
    /// The place is outside the data's coverage.
    #[error("outside the grid")]
    OutsideGrid,
    /// The download failed.
    #[error(transparent)]
    Download(#[from] Fault),
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        match error {
            Error::Truncated { what }
            | Error::Corrupt { what }
            | Error::Unsupported { what }
            | Error::Missing(what) => Self::Unreadable(what),
            Error::Implausible(what) => Self::Implausible(what),
            Error::OutsideGrid => Self::Unreadable("place outside the grid"),
            Error::Download(fault) => fault,
        }
    }
}

/// The only thing this crate asks of `sl-core` that can fail is reading a time.
impl From<sl_core::Error> for Error {
    fn from(_: sl_core::Error) -> Self {
        Self::Corrupt { what: "time" }
    }
}
