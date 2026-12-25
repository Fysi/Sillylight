//! British English. Every line is written by hand, and every joke stands behind its plain fact.
//!
//! The whole script, plain and witty, is in `tests/snapshots/script__the_whole_script.snap`.

mod asides;
mod numbers;
mod plain;
mod when;

use sl_core::{Phrasebook, Say, say::Context};

/// The words for `en-GB`.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnGb;

impl Phrasebook for EnGb {
    fn locale(&self) -> &'static str {
        "en-GB"
    }

    fn plain(&self, say: &Say, ctx: &Context<'_>) -> String {
        plain::sentence(say, ctx)
    }

    fn witty(&self, say: &Say, ctx: &Context<'_>) -> Vec<String> {
        let fact = plain::sentence(say, ctx);
        asides::asides(say).iter().map(|aside| format!("{fact} {aside}")).collect()
    }
}
