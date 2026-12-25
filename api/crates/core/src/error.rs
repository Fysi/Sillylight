//! The one error enum every crate uses.
//!
//! Every message is fixed text chosen here, never text from a user, a URL or a provider. Upstream error
//! bodies quote coordinates, and errors end up in logs, so there is nowhere to put such text.

/// Why a provider let us down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error("no answer in time")]
    Timeout,
    #[error("could not connect")]
    Network,
    #[error("status {0}")]
    Status(u16),
    #[error("refused, over its limit")]
    Limited { retry_after_secs: Option<u32> },
    #[error("unreadable answer: {0}")]
    Unreadable(&'static str),
    /// It parsed, but no real measurement looks like this.
    #[error("implausible value: {0}")]
    Implausible(&'static str),
    #[error("too large")]
    TooLarge,
    /// Fewer files or hours than the job needs.
    #[error("incomplete: {0}")]
    Incomplete(&'static str),
}

/// What went wrong. The API layer maps each to a status code.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Shown to the caller, so say what to fix.
    #[error("invalid input: {0}")]
    InvalidInput(&'static str),
    #[error("not found")]
    NotFound,
    /// The place is outside every region we serve.
    #[error("no region covers this place")]
    NotCovered,
    #[error("missing or wrong token")]
    Unauthorized,
    #[error("rate limited, retry after {retry_after_secs} s")]
    RateLimited { retry_after_secs: u32 },
    /// This caller has as many as they may have. Waiting does not help, or not soon. Say what to do instead.
    #[error("limit reached: {0}")]
    LimitReached(&'static str),
    /// Made by another version of the patch code, or damaged. The phone has to make it again.
    #[error("the patch cannot be read any more")]
    PatchOutdated,
    /// Somebody else is fetching the same thing right now.
    #[error("being fetched, retry after {retry_after_secs} s")]
    Busy { retry_after_secs: u32 },
    /// Our own daily allowance for `what` is used up.
    #[error("over budget for {what}, retry after {retry_after_secs} s")]
    OverBudget { what: &'static str, retry_after_secs: u32 },
    #[error("{provider}: {fault}")]
    Upstream { provider: &'static str, fault: Fault },
    #[error("storage failed: {0}")]
    Storage(&'static str),
    #[error("internal error: {0}")]
    Internal(&'static str),
}

impl Error {
    pub const fn upstream(provider: &'static str, fault: Fault) -> Self {
        Self::Upstream { provider, fault }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
