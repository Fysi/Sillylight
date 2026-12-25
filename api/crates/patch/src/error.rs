/// Everything that can go wrong while building a patch.
///
/// Messages never contain a coordinate: a pin is personal data.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PatchError {
    #[error("the object does not exist")]
    NotFound,
    #[error("the data server answered {status}")]
    Upstream { status: u16 },
    #[error("the data server could not be reached: {0}")]
    Transport(String),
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
    #[error("the point is outside Great Britain")]
    OutsideGreatBritain,
    #[error("no laser scan covers this spot")]
    NoCoverage,
    #[error("stored skyline is not readable: {0}")]
    BadSkyline(&'static str),
    #[error("a built-in table is damaged: {0}")]
    BadAsset(&'static str),
    #[error("could not write the picture")]
    Image,
}
