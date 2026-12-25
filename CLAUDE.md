# Sillylight

UK-first weather API (Rust on Cloudflare Workers) and an Android app. This repo is public.

## Checking work

- `./verify api` is the pass/fail check for Rust and `./verify android` for the app. CI runs the same script. Report its last lines.
- One test while iterating: `cd api && cargo test -p sl-engine <name>`.
- `SKIP` means nobody checked it.
- `./verify api --bless` regenerates `api/openapi.json` and accepts snapshots. Read that diff before committing: it is an API or wording change.

## Decisions the code doesn't explain

`docs/design.md` is the spec. The points most often got wrong:

- Cloudflare resources are always `sillylight-weather-*`. Plain `sillylight` is a different project in the same account.
- API first. A feature works and is tested in the API before the app uses it.
- A new country must cost one new `region-xx` crate. Anything only the UK has goes in `region-gb`. Wording goes in a locale crate, because language is not region.
- An exact pin is someone's home. It arrives in a POST body, answers that request, and never goes into a log, URL, cache, database or fixture. Everything else uses the rounded cell.
- If a source is missing, say so in the response or serve the last good run with its age. Never fill the gap with a plausible number.
- Met Office data and WeatherNext 3 are never combined into one number, because their licences conflict. WeatherNext 3 is never shown on its own for a future time, and no response gives its weight.
- Wording is hand-written, and every witty line has a plain version. No language model runs in the product.
- No AI-generated graphics anywhere, including icons, store art and placeholders.

## Public repo

- Local secrets go in `api/worker/.dev.vars`. A secret that reaches a commit must be revoked. Deleting it is not enough.
- Test locations are public landmarks, such as the Royal Observatory in Greenwich.
- Recorded upstream data needs its source and licence in `fixtures/ATTRIBUTION.md`. If the licence doesn't clearly allow republishing, use a hand-made fixture. That includes all WeatherNext 3 output.
