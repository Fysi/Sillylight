use core::fmt;
use core::future::Future;

/// A GET request. The URL can hold an API key and a grid cell, so `Debug` prints neither.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpRequest {
    url: String,
}

impl HttpRequest {
    pub(crate) fn get(url: String) -> Self {
        Self { url }
    }

    /// The full URL, including any API key. Pass it to the fetcher and nowhere else.
    pub fn url(&self) -> &str {
        &self.url
    }
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shown = self.url.split('?').next().unwrap_or_default();
        write!(f, "HttpRequest(GET {shown}?<redacted>)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    /// Header names in any case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("request timed out")]
    Timeout,
    #[error("could not reach the provider")]
    Unreachable,
}

/// The only way this crate reaches the network. Futures are not `Send`, because Workers' are not.
pub trait HttpClient {
    fn get(&self, request: &HttpRequest) -> impl Future<Output = Result<HttpResponse, TransportError>>;
}
