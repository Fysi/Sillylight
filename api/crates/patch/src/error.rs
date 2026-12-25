use sl_core::{Error, Fault};

/// Everything that can go wrong while reading a scan or drawing from it. Fixed text only: a pin is personal data.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatchError {
    /// The bytes could not be fetched.
    #[error(transparent)]
    Source(#[from] Error),
    #[error("the file ended before the data did")]
    Truncated,
    #[error("not a readable TIFF: {0}")]
    BadTiff(&'static str),
    #[error("TIFF feature not supported: {0}")]
    Unsupported(&'static str),
    #[error("compressed data is damaged: {0}")]
    BadCompression(&'static str),
    #[error("not a readable zip: {0}")]
    BadZip(&'static str),
    #[error("request is larger than this service allows: {0}")]
    TooLarge(&'static str),
    #[error("could not write the picture")]
    Image,
}

impl PatchError {
    /// The same thing as the rest of the service says it. `provider` published the file.
    #[must_use]
    pub fn from_provider(self, provider: &'static str) -> Error {
        let fault = match self {
            Self::Source(error) => return error,
            Self::Image => return Error::Internal("picture"),
            Self::Truncated => Fault::Incomplete("file"),
            Self::TooLarge(_) => Fault::TooLarge,
            Self::BadTiff(what)
            | Self::Unsupported(what)
            | Self::BadCompression(what)
            | Self::BadZip(what) => Fault::Unreadable(what),
        };
        Error::upstream(provider, fault)
    }
}
