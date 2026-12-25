use async_trait::async_trait;
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use sl_core::{
    Fault,
    ports::{ByteStream, HttpClient, HttpReply, HttpRequest, Method},
};
use wasm_bindgen::JsCast;
use wasm_streams::{ReadableStream, readable::IntoStream};
use worker::{
    AbortSignal, Fetch, Headers, Request, RequestInit, RequestRedirect,
    js_sys::Uint8Array,
    send::{IntoSendFuture, SendWrapper},
    web_sys,
};

pub struct Internet;

#[async_trait]
impl HttpClient for Internet {
    async fn send(&self, request: HttpRequest) -> Result<HttpReply, Fault> {
        let Exchange { status, headers, mut body } = open(request).into_send().await?;
        let mut bytes = BytesMut::new();
        while let Some(chunk) = body.next().await? {
            bytes.extend_from_slice(&chunk);
        }
        Ok(HttpReply { status, headers, body: bytes.freeze() })
    }

    async fn stream(&self, request: HttpRequest) -> Result<(u16, Box<dyn ByteStream>), Fault> {
        let Exchange { status, body, .. } = open(request).into_send().await?;
        Ok((status, Box::new(body)))
    }
}

struct Exchange {
    status: u16,
    headers: Vec<(String, String)>,
    body: Body,
}

/// Sends the request and returns as soon as the headers are here.
async fn open(request: HttpRequest) -> Result<Exchange, Fault> {
    // Goes off even while the body is arriving, so there is one deadline for everything.
    let deadline = AbortSignal::from(web_sys::AbortSignal::timeout_with_u32(request.timeout_ms));
    let max_bytes = request.max_bytes;
    let outbound = outbound(request).map_err(|_| Fault::Network)?;
    let reply = Fetch::Request(outbound).send_with_signal(&deadline).await;
    let reply = web_sys::Response::from(reply.map_err(|_| broken(&deadline))?);
    let headers: Vec<_> = Headers(reply.headers()).entries().collect();
    let chunks = reply.body().map(|body| ReadableStream::from_raw(body.unchecked_into()).into_stream());
    let promised = promised_bytes(&headers);
    if promised.is_some_and(|size| size > max_bytes) {
        return Err(Fault::TooLarge);
    }
    let body =
        Body { chunks: SendWrapper(chunks), deadline, room: max_bytes, missing: promised.unwrap_or(0) };
    Ok(Exchange { status: reply.status(), headers, body })
}

/// A redirect comes back as its own status. None of the hosts we use should send one, and following it would take
/// our key or somebody's cell to a host nobody chose.
fn outbound(request: HttpRequest) -> worker::Result<Request> {
    let headers = Headers::new();
    for (name, value) in &request.headers {
        headers.append(name, value)?;
    }
    let mut init = RequestInit::new();
    init.with_headers(headers).with_redirect(RequestRedirect::Manual);
    if let Method::Post(body) = &request.method {
        init.with_method(worker::Method::Post).with_body(Some(Uint8Array::from(body.as_ref()).into()));
    }
    Request::new_with_init(&request.url, &init)
}

/// How long the body says it is. Unknown when it was compressed on the way: the length is of the packed bytes, and
/// we see the unpacked ones.
fn promised_bytes(headers: &[(String, String)]) -> Option<usize> {
    let header = |wanted: &str| headers.iter().find(|(name, _)| name == wanted).map(|(_, value)| value);
    if header("content-encoding").is_some() { None } else { header("content-length")?.parse().ok() }
}

fn broken(deadline: &AbortSignal) -> Fault {
    if deadline.aborted() { Fault::Timeout } else { Fault::Network }
}

/// A body on its way in. Dropping it cancels the rest.
///
/// This reads the stream itself, because `worker::ByteStream` takes some broken connections for the end.
struct Body {
    /// `None` for a reply without a body, and once it has ended or failed.
    chunks: SendWrapper<Option<IntoStream<'static>>>,
    deadline: AbortSignal,
    /// Bytes we still accept.
    room: usize,
    /// Bytes the server still owes us.
    missing: usize,
}

#[async_trait]
impl ByteStream for Body {
    async fn next(&mut self) -> Result<Option<Bytes>, Fault> {
        let Some(mut chunks) = self.chunks.0.take().map(SendWrapper) else { return Ok(None) };
        let read = async { chunks.0.next().await.map(SendWrapper) };
        let bytes = match read.into_send().await.map(|read| read.0) {
            Some(Ok(chunk)) => Bytes::from(Uint8Array::new(&chunk).to_vec()),
            Some(Err(_)) => return Err(broken(&self.deadline)),
            None if self.missing > 0 => return Err(Fault::Network),
            None => return Ok(None),
        };
        self.room = self.room.checked_sub(bytes.len()).ok_or(Fault::TooLarge)?;
        self.missing = self.missing.saturating_sub(bytes.len());
        self.chunks.0 = Some(chunks.0);
        Ok(Some(bytes))
    }
}
