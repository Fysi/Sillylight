Weather that says how sure it is, for the UK first. The forecast opens with one sentence and the chance behind it, and
the outlook goes on for two weeks. Receipts say how our forecasts turned out. Patches say where the sun falls in a
garden, worked out from laser scans. Moments watch a time that matters to you. `/v1/regions` lists where all this
works.

For trying it out: `https://sillylight-weather-api-staging.theashtons.workers.dev`. This is a staging server. It can
change or be empty without notice, and its address will not last.

**Chances** are percentages from 5 to 95 in steps of 5. Nothing is ever certain or impossible, and finer steps would
claim more than a forecast knows. A 5 can mean next to nothing.

**Times** are UTC. `time_zone` is the IANA name of the time zone there, for showing them. A date without a time is
local.

**Places** are rounded to 0.01 degrees, and more decimals are refused. An exact pin goes only in the body of
`POST /v1/patches` and `POST /v1/patches/preview`. It is used once and is not kept.

**Sentences** are ready to show. In a forecast they hold until `valid_until`. Elsewhere they hold until the next local
midnight, or until the end of the `window` beside them if that comes first. What `/v1/sky` says about a rainbow is old
after a few minutes. Do not show old sentences: show the numbers and their age.

**`locale`** has to be one that we have words for, or the request is refused. Leave it out to get the `default_locale`
of the region, which always works.

**`mood`** is for your whole screen, not only for our sentences. On `witty`, show `text`. On `plain`, add no jokes of
your own. On `hazard`, add no jokes and nothing that reassures, and link to the official warnings. A forecast has the
address in `warnings.url`: put it right under the headline, or above everything when `official_first` is true. For other
replies it is the `warnings_url` of the region.

**Credits.** Every reply with data has `sources`, and clients must show each `credit` in it. The licence of the data is
there too. Both can differ from one reply to the next.

**New things may come.** Within v1, replies may gain fields, enum values and union tags. Ignore the ones you do not
know, also inside lists. Where you cannot, take an unknown `mood` for `plain`, and go by the HTTP status when you do not
know the `code` of a problem.
