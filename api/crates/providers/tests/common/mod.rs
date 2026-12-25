#![allow(dead_code, clippy::unwrap_used, clippy::panic)]
use std::cell::RefCell;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use sl_providers::{HttpClient, HttpRequest, HttpResponse, TransportError};

pub const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");
pub const PRIVATE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/private/");
/// Shortly after the responses were recorded.
pub const NOW: i64 = 1_798_193_600;

pub fn read(name: &str) -> Vec<u8> {
    let path = if name.starts_with('/') { name.to_owned() } else { format!("{FIXTURES}{name}") };
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

pub fn headers(name: &str) -> Vec<(String, String)> {
    String::from_utf8(read(name))
        .unwrap()
        .lines()
        .filter_map(|l| l.split_once(": "))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

pub fn answer(status: u16, body: &str) -> Result<HttpResponse, TransportError> {
    Ok(HttpResponse { status, headers: Vec::new(), body: read(body) })
}

/// Runs a future that never really waits.
pub fn now_or_panic<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("the fake client never waits"),
    }
}

/// Answers from a script and remembers every URL.
#[allow(missing_debug_implementations)]
pub struct Fake<F> {
    pub urls: RefCell<Vec<String>>,
    script: F,
}

impl<F: Fn(&str, usize) -> Result<HttpResponse, TransportError>> Fake<F> {
    pub fn new(script: F) -> Self {
        Self { urls: RefCell::new(Vec::new()), script }
    }
}

impl<F: Fn(&str, usize) -> Result<HttpResponse, TransportError>> HttpClient for &Fake<F> {
    async fn get(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.urls.borrow_mut().push(request.url().to_owned());
        let count = self.urls.borrow().len();
        (self.script)(request.url(), count)
    }
}
