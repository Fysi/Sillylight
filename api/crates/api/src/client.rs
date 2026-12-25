//! Who is calling: rate limits, country and install token.

use crate::{App, problem::Problem};
use axum::extract::FromRequestParts;
use http::{HeaderMap, header::AUTHORIZATION, request::Parts};
use sha2::{Digest, Sha256};
use sl_core::{Error, ports::Pace};
use std::{fmt::Write, net::IpAddr};

const CLIENT_IP_HEADER: &str = "cf-connecting-ip";
pub const COUNTRY_HEADER: &str = "cf-ipcountry";
const RETRY_AFTER_SECS: u32 = 60;

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// Add to a handler's arguments to count the request against the caller's limit.
///
/// A broken limiter lets the request through.
pub struct RateLimited;

/// The same for requests that use up something everybody shares. Counted apart, with a lower limit.
pub struct CostlyRateLimited;

async fn count(parts: &Parts, app: &App, pace: Pace) -> Result<(), Problem> {
    match app.ports.limiter.allow(pace, &client_key(&parts.headers)).await {
        Ok(false) => Err(Error::RateLimited { retry_after_secs: RETRY_AFTER_SECS }.into()),
        Ok(true) => Ok(()),
        Err(error) => {
            app.ports.telemetry.fault("limiter", &error);
            Ok(())
        }
    }
}

impl FromRequestParts<App> for RateLimited {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Problem> {
        count(parts, app, Pace::Ordinary).await.map(|()| Self)
    }
}

impl FromRequestParts<App> for CostlyRateLimited {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Problem> {
        count(parts, app, Pace::Costly).await.map(|()| Self)
    }
}

/// One key per IPv4 address or IPv6 /64, since one home gets a whole /64.
fn client_key(headers: &HeaderMap) -> String {
    match header(headers, CLIENT_IP_HEADER).and_then(|value| value.parse::<IpAddr>().ok()) {
        Some(IpAddr::V4(v4)) => v4.to_string(),
        Some(IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => format!("{:x}/64", v6.to_bits() >> 64),
        },
        None => "unknown".to_owned(),
    }
}

/// The caller's two-letter country, as Cloudflare sees it. Only used for licence terms, and never logged.
///
/// `None` when nobody knows, which includes Cloudflare's `XX` for unknown and `T1` for Tor. The Worker sets the
/// header itself, over anything the caller sent.
pub struct Country(pub Option<String>);

fn country(headers: &HeaderMap) -> Option<String> {
    let code = header(headers, COUNTRY_HEADER)?.to_ascii_uppercase();
    let known = code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase()) && code != "XX";
    known.then_some(code)
}

impl FromRequestParts<App> for Country {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, _app: &App) -> Result<Self, Problem> {
        Ok(Self(country(&parts.headers)))
    }
}

/// The install whose token came with the request.
pub struct Install(pub String);

impl FromRequestParts<App> for Install {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Problem> {
        let token = header(&parts.headers, AUTHORIZATION.as_str())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token.trim())
            .ok_or(Error::Unauthorized)?;
        let id = app.ports.db.install_by_token(&token_hash(token)).await?;
        Ok(Self(id.ok_or(Error::Unauthorized)?))
    }
}

/// What the database keeps instead of the token. A plain hash is enough for 256 random bits.
pub(crate) fn token_hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().fold(String::with_capacity(64), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(ip: &str) -> String {
        let mut headers = HeaderMap::new();
        headers.insert(CLIENT_IP_HEADER, ip.parse().unwrap());
        client_key(&headers)
    }

    #[test]
    fn ipv6_neighbours_share_a_key() {
        assert_eq!(key("2001:db8:1:2::1"), key("2001:db8:1:2:ffff::9"));
        assert_ne!(key("2001:db8:1:2::1"), key("2001:db8:1:3::1"));
    }

    #[test]
    fn ipv4_is_used_whole_even_when_mapped() {
        assert_eq!(key("192.0.2.7"), "192.0.2.7");
        assert_eq!(key("::ffff:192.0.2.7"), "192.0.2.7");
    }

    #[test]
    fn missing_or_silly_addresses_share_one_key() {
        assert_eq!(client_key(&HeaderMap::new()), "unknown");
        assert_eq!(key("banana"), "unknown");
    }

    #[test]
    fn a_country_is_two_letters_or_unknown() {
        let read = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(COUNTRY_HEADER, value.parse().unwrap());
            country(&headers)
        };
        assert_eq!(read("gb").as_deref(), Some("GB"));
        for unknown in ["XX", "T1", "", "G", "GBR", "G1"] {
            assert_eq!(read(unknown), None, "{unknown}");
        }
        assert_eq!(country(&HeaderMap::new()), None);
    }

    #[test]
    fn tokens_are_stored_as_sha256() {
        // printf abc | sha256sum
        let want = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(token_hash("abc"), want);
    }
}
