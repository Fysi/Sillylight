/// Everything that can go wrong while reading Met Office data.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    /// A partially downloaded file does not hold these bytes yet. Drivers fetch them and try again.
    #[error("bytes {offset}+{len} are not loaded")]
    NeedBytes {
        /// Offset of the first missing byte.
        offset: u64,
        /// Number of bytes wanted.
        len: usize,
    },
    /// The data ends before the structure it describes.
    #[error("{what} is truncated")]
    Truncated {
        /// What was being read.
        what: &'static str,
    },
    /// The bytes contradict the format.
    #[error("corrupt {what}")]
    Corrupt {
        /// What was being read.
        what: &'static str,
    },
    /// Valid data that uses a feature this reader does not implement.
    #[error("unsupported: {what}")]
    Unsupported {
        /// The feature.
        what: &'static str,
    },
    /// An object, dataset or attribute that must be there is not.
    #[error("missing {0}")]
    Missing(String),
    /// A text value could not be parsed.
    #[error("cannot parse {what} from {value:?}")]
    Parse {
        /// What was expected.
        what: &'static str,
        /// The offending text, shortened.
        value: String,
    },
    /// The server answered with a status we cannot use.
    #[error("HTTP {status} for {url}")]
    Http {
        /// Status code.
        status: u16,
        /// Requested address.
        url: String,
    },
    /// The request never completed.
    #[error("transport: {0}")]
    Transport(String),
    /// The place is outside the data's coverage.
    #[error("outside the grid")]
    OutsideGrid,
    /// A stored row belongs to a different site than the one asked for.
    #[error("row belongs to site {found}, wanted {wanted}")]
    SiteMismatch {
        /// Site asked for.
        wanted: String,
        /// Site found in the row.
        found: String,
    },
}

impl Error {
    pub(crate) fn parse(what: &'static str, value: &str) -> Self {
        Self::Parse { what, value: value.chars().take(80).collect() }
    }
}

/// The only thing this crate asks of `sl-core` that can fail is reading a time.
impl From<sl_core::Error> for Error {
    fn from(_: sl_core::Error) -> Self {
        Self::Corrupt { what: "time" }
    }
}
