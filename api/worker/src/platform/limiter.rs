use async_trait::async_trait;
use sl_core::{
    Error, Result,
    ports::{Pace, RateLimiter},
};
use worker::Env;

/// The limits themselves are in the Wrangler configuration.
pub struct Limiter(pub Env);

#[async_trait]
impl RateLimiter for Limiter {
    async fn allow(&self, pace: Pace, key: &str) -> Result<bool> {
        let binding = match pace {
            Pace::Ordinary => "ORDINARY_LIMIT",
            Pace::Costly => "COSTLY_LIMIT",
        };
        let limiter = self.0.rate_limiter(binding).map_err(|_| Error::Storage("no rate limiter"))?;
        let outcome = limiter.limit(key.to_owned()).await.map_err(|_| Error::Storage("rate limiter"))?;
        Ok(outcome.success)
    }
}
