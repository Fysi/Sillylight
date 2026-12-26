# Design

What Sillylight does and the decisions behind it. If the code and this file disagree, one of them is a bug.

## What it is for

A UK weather app that is honest about how sure it is, marks its own homework, and knows where the sun falls in your garden. The claim is the combination: shade worked out from your own skyline, joined to the chance of cloud, with published scores. Rain and temperature still come from a 2 km forecast, and the app says so.

### The first 60 seconds

This is an acceptance test, not a mood board.

| Time | What happens |
|---|---|
| 0 to 5 s | Opens on a live sky for a default place, with one line of copy and no permission request |
| 5 to 20 s | Enter a postcode or tap location. See the forecast and "the last fortnight at your place" |
| 20 to 45 s | "Find your garden": the laser-scan relief appears, and shade moves as you drag a finger across the day |
| 45 to 60 s | The best spot for a chair, or the day the sun comes back. Then "Watch a moment" with the next notable date filled in |

Four screens: **Now, Patch, Moments, Receipts**.

## Names on Cloudflare

Every resource is called `sillylight-weather-*`. The plain name `sillylight`, the KV namespace with that title and `sillylight.thefysi.uk` belong to a different project, on branch `ccr-9cc675c8-dpqwjf`. The deploy script refuses any other prefix. Nothing else in the account is read from, bound or changed.

## Sources, and what may be mixed

| Need | Source | Licence class |
|---|---|---|
| Days 0 to 5: temperature, feels-like, rain chance, snow, lightning, wind, gusts, cloud, humidity, pressure, visibility, UV | Met Office blended spot files (BPF) | `ShareAlike` (CC BY-SA 4.0) |
| Sunshine, for drying washing | Open-Meteo ensemble host, open models only | `Open` |
| Outlook: day parts to 14 days | WeatherNext 3 blended with ECMWF IFS and AIFS and NOAA GEFS | `WeatherNext` |
| Versions of a moment | Individual ensemble members | as the model |
| What happened: rain | A station's gauge within 5 km, or else the 1 km radar at the place | `ShareAlike` |
| What happened: temperature, wind, frost | Met Office land stations | `ShareAlike` |
| Skyline | National LiDAR | per survey |

Rules the engine enforces:

1. A `ShareAlike` value and a `WeatherNext` value are never combined into one number. They may sit side by side, each with its own credit.
2. BPF is already calibrated. It is never blended or smoothed, only capped and rounded for display.
3. WeatherNext 3 appears only in the outlook, only when at least two other systems cover the period, and with at most a third of the weight. The outlook is day parts, whole-degree ranges and chances in 5% steps. No response gives a weight or a value for one model at a future time. The code is public, so a reader can work out that every system counts the same. The rounding and the small share are what keep a WeatherNext 3 value from being read back out. That only holds for one blend. Anybody can get the open runs, so a second average with the same WeatherNext 3 run would narrow it down. So a square keeps the open runs that a WeatherNext 3 run was first blended with until its next run comes. Twice a day that leaves the blend one open run behind, for about four and a half hours. If no new WeatherNext 3 run comes, the blend goes once it is more than a day behind. Answers without WeatherNext 3 always have the newest open runs.
4. Raw WeatherNext 3 values are kept apart, tagged by run, and can be purged. `WN3_ENABLED=false` removes it from everything.
5. WeatherNext 3 is left out for requests from the countries Google's terms exclude.
6. Every data response carries `sources[]`: provider, licence, licence URL, credit line and whether we changed the data.

The outlook starts at day 0, so WeatherNext 3 is visible from day 0. Up to day 5 it is a **second opinion** beside the Met Office forecast, and disagreement between them is useful information. After day 5 it is the forecast.

## Definitions

- **Rain** is 0.2 mm or more in a clock hour. Every probability and observation carries its `RainEvent { min_mm, period_h }`, and the scorer rejects a mismatched pair. BPF has no 0.2 mm threshold, so it is interpolated between 0.1 and 0.25 mm.
- **What happened** is judged by a gauge for 0.2 mm in 12 hours. At about 9 in 10 places there is none within 5 km, and the radar judges 0.5 mm: under 0.2 mm is dry (right 96 times in 100), 1 mm or more is rain (92 in 100), and in between it cannot tell (16% of days). It misses drizzle, so asked about 0.2 mm, one in four of the days it calls dry would be wrong. The region's score uses gauges only.
- **Chances** are never shown as 0% or 100%, and go in 5% steps from 5 to 95.
- **Timing** is a range from the forecast's own spread. The start and the end of rain are out by about an hour either way, so neither range is ever tighter than two hours. A danger names the hours that meet its limit, and that can be a single one.
- **Settled** is 90% or more, or 10% or less, on three looks at least 3 hours apart. **Flipped** is three runs in a row on the other side of 50%. Both came from nine December days, so `engine/src/moments.rs` marks them as provisional.
- **Cell**: a place rounded to 0.01 degrees. Requests with more decimals are refused, so an exact position cannot end up in a URL.
- **Times** are UTC in the API, with the region's time zone given beside them.

## Voice

Three states, chosen for the whole screen:

| State | When | Effect |
|---|---|---|
| `Witty` | Warnings are fresh and clear. If no warnings source is connected yet, only when nothing in the next 12 hours comes close to its hazard limit | Fact first, one joke |
| `Plain` | The user asked for it, a warnings check is stale, or there is no warnings source and something in the next 12 hours comes close | Same facts, no jokes |
| `Hazard` | Any warning, any hazard limit met in the next 24 hours, or an input needed to rule one out is missing | Plain, and every line that `Say::reassures` lists is dropped |

Close is half as likely as a limit that is met: 1 in 20 where the limit counts from 1 in 10, 15% for ice. Any fog, less than 1,000 m, is close too, because the forecast says little about how thick it gets. So is a 1 in 10 chance that it feels like 26°C, because a heatwave hurts people below our limit of 30. Otherwise the margin is as wide as the forecast is unsure. A day's rain is one number for the whole 24 hours. After 12 hours, not meeting the limit is enough: a 20% chance that the ground freezes at 4am does not stop a joke about the washing at 1pm.

Before, the margin was fixed amounts, such as 38 mph where the limit is 45, for all 24 hours. That silenced jokes on days that were windy but short of the limit. The share of the time, on the forecast of 25 December 2026 for four windy days, every three hours:

| | `Hazard` | `Plain`, before and now | `Witty`, before and now |
|---|---|---|---|
| 1,114 sites all over the UK | 46% | 32%, 11% | 22%, 43% |
| The 30 largest towns | 20% | 39%, 12% | 41%, 68% |

Before, wind alone was behind 59% of the `Plain` ones, wind together with a wet day 15%, and ice alone 1%. Now 7% of the `Witty` ones have an hour in the next 24 where gusts of 38 mph or more are likelier than not. Before, none had.

`official_first` says when the way to the official warnings goes above everything, the headline included: a warning is in force, something severe is in the next 24 hours, or too much is missing to rule that out. Severe is a 1 in 10 chance of gusts of 60 mph, of 20 mm of rain in an hour or 50 in a day, of fog under 50 m, or of a day that feels like 35°C or −15°C; or a 50% chance of snow or 30% of lightning. Ice alone never is. These limits are our own. On four windy December days, places below 300 m were at `Hazard` 47% of the time and at `official_first` 3%. On any other `Hazard` the link stands right under the headline.

- The joke is on the weather or on us. Never on the user, their area or their accent.
- Never funny: ice, flood, storm damage, heat, lightning, snow on roads.
- Never written at all: "safe", "fine to drive", "roads are OK", "no need to worry".
- No repeat of a line within 14 days.
- Copy lives in a locale crate, with one plain sentence for every fact in `Say`, so that a fact without words does not compile. Language is a separate setting from region.
- Official warnings are linked to, never graded, reworded or imitated.

## Colour

A colour that tells you something stays as it is. The wallpaper colours what frames it and what you touch.

Wallpaper colours are on unless somebody turns them off in Settings. The app then takes them from the sky. Shapes, type and motion are Material 3 Expressive either way.

| | Its own colours | From the wallpaper |
|---|---|---|
| Sky | All of the picture and the white words on it | The page below it, the controls, and the button to choose a place |
| Skies of a moment | Every sky, and the samples in the key | The frame round the chosen one, the count in the headline, the frame for keyboard focus |
| Model of the garden | Ground, roofs, trees, sun, shade, holes, and the sun in the chart | The board that the model stands on, the chair, the chips and the slider |
| Receipt | The paper, and everything on record, in ink | The name at the top and the stripe under it, as a shop has them on its rolls |
| Severe weather | Everything | Nothing |

Severe weather is slate, white and grey on every phone, because a pink wallpaper must not make a red warning look sweet. It is not red, because how bad it is, is for the Met Office to say. The same goes for the bar below that screen, the official button on the sky, the card about warnings, and the widget while a warning is in force or the official page goes first.

What is coloured from the wallpaper has to be readable with any wallpaper, greys included. `ColoursTest` measures it.

## How the code is split

| Crate in `api/crates` | Holds |
|---|---|
| `core` | Shared types and traits: `Ports`, `Region`, `OutlookSource`, `Phrasebook`, `PatchMaker`. No I/O, no clock |
| `engine` | Decisions. Pure functions from numbers to `Say` facts |
| `locale-en-gb` | The words for each `Say` |
| `region-gb` | Everything only the UK has: which files to load, laser scans, postcodes, bank holidays |
| `metoffice` | Readers for the Met Office file formats |
| `patch` | Terrain, skylines and shade, for any country |
| `providers` | Open-Meteo and WeatherNext 3 |
| `api` | Routes, response types, background jobs |
| `testkit` | In-memory ports and a made-up country |

`api/worker` connects the traits to Cloudflare and holds no logic. A handler fetches, the engine decides, the locale finds the words. Requests read Met Office data from stored files only; queue jobs do the downloading. These are fetched while the caller waits: Open-Meteo data that nobody has asked for before (the outlook of a new cell, and the model that stands in when the Met Office files are late), a postcode, and pieces of laser scans that are still in a public bucket.

A new country is one `region-xx` crate, and a locale crate if nobody here speaks its language yet. Both are then named in `api/Cargo.toml`, `api/worker/Cargo.toml` and `api/worker/src/parts.rs`. It needs a forecast of its own: the model that stands in only covers the British Isles and their neighbours. The app asks for `gb` and shows miles an hour, so it needs work too.

## Features

**Forecast.** One sentence on what will happen, how sure we are and how wide the timing is, with the record for similar calls one tap away. The hourly table is lower down. If the home screen could be mistaken for the Met Office app, it has failed.

**Receipts.** Forecasts issued the evening before, against what fell. The first fortnight is replayed from archived forecasts, labelled as such and kept separate from live scores. Worst recent miss first. Counts only below 30 independent days. Always name the source and its distance. The forecast's chances of rain are of 0.2 mm, so name the amount when a receipt's is not. Beside the score, say how many firm calls nobody could judge.

**Patch.** The exact pin goes to the server in a request body, is used to answer that request and is not kept. The phone sends it again for each new try. The server returns the finished patch and forgets it. The phone stores it and sends it back when it wants patch-aware answers. A patch is an area about 5 m across, not a point, because moving 2 m can change the answer completely. It gives:
- a relief picture and a height grid, so the phone can draw moving shade
- how much of the area is in sun through the day, in 5 minute steps
- where to put the chair
- the first day the sun comes back, when nearby points agree on it
- how much open sky there is, for frost

Wind shelter and parking advice are out: the evidence is too weak and the cost of being wrong is too high.

**Moments.** Pick a time and place, or take a suggestion such as the next bank holiday. Each version of that day from the ensemble is drawn as its own small sky, sorted from grim to glorious. As runs arrive the skies start to match. The headline is the count, "13 of 18 stay dry". At most three notifications. On Android 16 and later a moment also has a Live Update, which makes no sound and does not count as one of the three: from an hour before it begins until it ends, the lock screen shows its hours, coloured by the chance of rain, our sentence, and when the forecast was made. It counts down to nothing, and once sent away it does not come back.

**Answers.** Washing line, windscreen, driest hour to go out. Windscreen is a comparison, never a clearance. It is left out when even the 10th percentile of the temperature stays above 8°C until the end of the morning, because no chance is given as less than 5% and that would be ice in a heatwave. An answer that is left out has no `line` and nothing in `missing`. One that lacks an input names it there, and the app shows that.

**Sky.** Live sky, rainbow, sunset, first frost. Rainbow only while the app is open, with the radar time shown.

**Sky as wallpaper.** Material You takes a phone's colours from its wallpaper, so the app offers the sky over your place as a live one. It is drawn like the sky on Now, without words or numbers, from what is on the phone: the live sky if it is less than an hour old, then this hour of a forecast less than three hours old, then only the time of day. It costs no request beyond the widget's hourly one, draws once a minute while somebody can see it, and moves for a few seconds when it appears. The phone hears of new colours at most once an hour, never while it is in use, and once for each dawn, day, dusk and night, whatever the clouds do. The exception is when Android restarts the wallpaper, as after a reboot: then it gets the present colours at once. Only the far north gets a second colour in a dusk or dawn that lasts for hours.

Any app may read the colours of a wallpaper. These give away roughly how light and how cloudy it is at your place, and somebody who notes for days when they change learns roughly where the sun rises and sets at those times. That is why it is a choice, made in Settings and confirmed in Android's own preview, and never suggested anywhere else.

Each answer carries a label: `good_estimate`, `rule_of_thumb` or `experimental`. `measured` and `just_for_fun` are in the contract, and nothing uses them yet.

Left out of the first version: frizz, petrichor, garden evening, settling snow, wind shelter, scans of Wales, Northern Ireland and Orkney, landmarks and islands in place search, dialect copy, BigQuery access to WeatherNext, Play Integrity.

## When something upstream fails

| Failure | Behaviour |
|---|---|
| BPF late | Serve the last run with its age for up to 12 hours, then Open-Meteo's UK models marked uncalibrated, never blended |
| Open-Meteo down or over quota | Days 0 to 5 carry on. The outlook serves its last run with its age. Answers name the input they lack |
| WeatherNext 3 down or off | Dropped. The outlook carries on with the other models and loses the label |
| Station late | The receipt stays pending and is retried for 24 hours |
| Radar missing | Use a station within 5 km, otherwise leave it unscored |
| LiDAR busy | The patch stays pending, with a retry time |
| Postcode service down | Names still work, because the list is in the binary. A postcode search says to try again later |
| Warnings check stale | Plain voice, and say the check failed. A warning from the last good check stays until its end time and keeps the voice at `Hazard` |
| No warnings source yet | Not a failure. Say that we do not have the official warnings and who does; the region gives the name. Jokes need a margin, see Voice |
| Nobody knows the caller's country | Treated as one Google's terms exclude: no WeatherNext 3 |

Nothing is ever filled in with a plausible number.

A dry day under a warning still gets a first line: that there is a warning. Sentences carry the time they stop being true, so a phone that has been offline shows hours and their age instead of yesterday's "dry until 3".

## Privacy

- No accounts. An install gets a random secret; only its hash is stored. Moments and reports need it, and someone else's id returns 404.
- Exact pins and postcodes travel in request bodies. The postcode goes on to one service, postcodes.io, also in a body. The middle of the postcode comes back to the phone, so that the garden scan opens on the right street. Upstream LiDAR requests are snapped to a fixed 500 m grid and cropped in memory, so the centre of the box says nothing.
- Workers invocation logs and traces are off. One structured line per request: id, route template, status, duration.
- A stored moment is a cell, a time window and a type. The user's own label stays on the phone. Deleted 7 days after it passes.
- One-tap reports tune things privately, never feed public scores and are deleted after 180 days. An install that owns nothing is deleted 30 days after it was made.
- `DELETE /v1/installs/me` deletes the install with its moments and reports. Backups keep them for up to 30 days, and the privacy notice says so. What everybody's forecasts share is not part of an install, so it stays a while. None of it says who asked:
  - The list of rounded places and hours to fetch versions for keeps an entry for up to three days after its last use.
  - A stored hour of the UK ensemble names the rounded places that were watched then. It goes one to two days after that hour.
  - The outlook and the stand-in forecast are kept by squares of 0.25 and 0.1 degrees, for three days at most.
  - The 5 km squares of England's laser scan that somebody asked for stay until their 40 GB are full. Then the ones that nobody has used for longest go. A note that a square has no scan is never deleted.
- On Android, pins and patches are excluded from cloud backup and device transfer.

A test records every outbound request and log line for a known pin and postcode, and fails if either appears.

## Limits

An open API can use up shared quotas, so these are checked in D1 before the work starts, not after: weighted Open-Meteo calls a day, new cells a day, patches, new installs and new moments a day in total, moments and reports per install. Waiting for a laser scan to arrive costs nothing.

The limit on new cells slows down someone who walks the map, and does not stop one who comes back every day. Their squares then need refreshing like all others, and with 30 squares that other people use that takes the whole allowance. New squares get a 503 for the rest of the day. Known ones are served from an older run: up to 37 hours old instead of 25 in a simulation of six days. No copy is kept for more than three days.

Patches need no token, so nothing links one to a phone. A rate limit per address covers them instead, with a lower limit for whatever uses up something shared: patches, new installs and new moments.

Over a shared limit, serve the Met Office part and list what is absent in `missing`, or answer 503 `over_budget` with `Retry-After`. Over a limit of the caller's own, 429. Points outside the region, which includes Dublin and Dieppe, are refused before any upstream call.
