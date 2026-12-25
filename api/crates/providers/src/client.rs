use core::fmt;

use serde::Deserialize;

use crate::error::{ProviderError, Rejection};
use crate::http::{HttpClient, HttpRequest, HttpResponse};
use crate::limits::{RateHeaders, Throttle};
use crate::meta::{RunMeta, parse_meta};
use crate::model::Model;
use crate::query::EnsembleQuery;
use crate::response::{Forecast, parse_ensemble};

pub const FREE_ENSEMBLE_HOST: &str = "ensemble-api.open-meteo.com";

/// Largest body accepted. The biggest recommended request is under 100 kB per cell.
pub const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// A commercial API key. It never prints itself.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    pub fn new(key: &str) -> Result<Self, ProviderError> {
        let ok = !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        ok.then(|| Self(key.to_owned())).ok_or(ProviderError::Config("API key has unexpected characters"))
    }

    pub(crate) fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

/// Where requests go. A key is only ever paired with a host the operator named for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    host: String,
    api_key: Option<ApiKey>,
}

impl Endpoint {
    pub fn free() -> Self {
        Self { host: FREE_ENSEMBLE_HOST.to_owned(), api_key: None }
    }

    pub fn commercial(host: &str, api_key: ApiKey) -> Result<Self, ProviderError> {
        let plain = host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
        if !plain || !host.ends_with(".open-meteo.com") {
            return Err(ProviderError::Config("host must be a plain open-meteo.com host name"));
        }
        if host == FREE_ENSEMBLE_HOST {
            return Err(ProviderError::Config("the free host takes no API key"));
        }
        Ok(Self { host: host.to_owned(), api_key: Some(api_key) })
    }

    /// Both settings present: commercial. Neither: free. One of them: an error, not a guess.
    pub fn from_settings(host: Option<&str>, key: Option<&str>) -> Result<Self, ProviderError> {
        match (host, key) {
            (None, None) => Ok(Self::free()),
            (Some(host), Some(key)) => Self::commercial(host, ApiKey::new(key)?),
            _ => Err(ProviderError::Config("set both the commercial host and key, or neither")),
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub(crate) fn api_key(&self) -> Option<&ApiKey> {
        self.api_key.as_ref()
    }
}

/// Talks to one Open-Meteo host. It never sleeps and never retries on its own: it says when to
/// come back and leaves the waiting to the caller's queue.
#[derive(Debug)]
pub struct OpenMeteoClient<H> {
    http: H,
    endpoint: Endpoint,
}

impl<H: HttpClient> OpenMeteoClient<H> {
    pub fn new(http: H, endpoint: Endpoint) -> Self {
        Self { http, endpoint }
    }

    /// One forecast per requested cell, in request order.
    pub async fn ensemble(
        &self,
        query: &EnsembleQuery,
        throttle: &mut Throttle,
        now: i64,
    ) -> Result<Vec<Forecast>, ProviderError> {
        throttle.admit(query.cost(), now)?;
        let response = match self.http.get(&query.request(&self.endpoint)).await {
            Ok(response) => response,
            Err(e) => {
                throttle.failed(now);
                return Err(e.into());
            }
        };
        let rate = RateHeaders::read(&response);
        if response.status == 429 {
            return Err(throttle.refused(&rate, &reason(&response), now));
        }
        if response.status >= 500 {
            throttle.failed(now);
            return Err(ProviderError::Status(response.status));
        }
        throttle.answered(query.cost(), &rate, now);
        match response.status {
            200 => parse_ensemble(query, checked_body(&response)?),
            400 => Err(ProviderError::Rejected(classify(&reason(&response)))),
            other => Err(ProviderError::Status(other)),
        }
    }

    /// The newest run of a model. These calls carry no rate-limit headers, so poll this and only
    /// spend quota when the run has changed.
    pub async fn latest_run(&self, model: Model) -> Result<RunMeta, ProviderError> {
        let url = format!("https://{}/data/{}/static/meta.json", self.endpoint.host(), model.metadata_id());
        let response = self.http.get(&HttpRequest::get(url)).await?;
        match response.status {
            200 => parse_meta(checked_body(&response)?),
            other => Err(ProviderError::Status(other)),
        }
    }
}

fn checked_body(response: &HttpResponse) -> Result<&[u8], ProviderError> {
    let bytes = response.body.len();
    if bytes > MAX_BODY_BYTES {
        return Err(ProviderError::TooLarge { bytes, limit: MAX_BODY_BYTES });
    }
    Ok(&response.body)
}

/// The `reason` of an error body, or an empty string. Kept inside this module.
fn reason(response: &HttpResponse) -> String {
    #[derive(Deserialize)]
    struct ErrorBody {
        #[serde(default)]
        reason: String,
    }
    serde_json::from_slice::<ErrorBody>(&response.body).map(|b| b.reason).unwrap_or_default()
}

fn classify(reason: &str) -> Rejection {
    let Some((head, value)) = reason.rsplit_once("from invalid String value ") else {
        return Rejection::Other;
    };
    let value: String = value.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(80).collect();
    if head.contains("MultiDomains") {
        Rejection::UnknownModel(value)
    } else {
        Rejection::UnknownVariable(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_in_pairs() {
        assert_eq!(Endpoint::from_settings(None, None).unwrap(), Endpoint::free());
        assert!(Endpoint::from_settings(Some("customer-ensemble-api.open-meteo.com"), None).is_err());
        assert!(Endpoint::from_settings(None, Some("abc")).is_err());
        assert!(Endpoint::from_settings(Some("customer-ensemble-api.open-meteo.com"), Some("abc")).is_ok());
    }

    #[test]
    fn a_key_only_goes_to_a_customer_host() {
        for host in
            [FREE_ENSEMBLE_HOST, "evil.example", "x.open-meteo.com/?a=", "open-meteo.com.evil.example", ""]
        {
            assert!(Endpoint::commercial(host, ApiKey::new("abc").unwrap()).is_err(), "{host}");
        }
        for key in ["", "a&b", "a b", "a\n"] {
            assert!(ApiKey::new(key).is_err());
        }
    }

    #[test]
    fn a_reason_with_a_coordinate_is_dropped() {
        assert_eq!(classify("Latitude must be in range of -90 to 90°. Given: 95.0."), Rejection::Other);
    }
}
