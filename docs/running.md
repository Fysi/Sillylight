# Running it

How to set up staging, deploy, and find out what is wrong. Run every command in `api/worker`.

There are two Workers from one build. `sillylight-weather-api-staging` answers requests. `sillylight-weather-jobs-staging` has no address: a cron plans work every five minutes and a queue runs it.

**Never use the plain name `sillylight` for anything.** It is another project in the same account. `wrangler` alone does not check that; `npm run deploy` does.

## Set up, once

1. In the Cloudflare dashboard: Workers Paid ($5 a month), and turn R2 on. The free plan stops a request after 10 ms of CPU, and a forecast needs about 30.
2. On the computer: Node 22.19 or newer and `rustup`, which reads the Rust version from `api/rust-toolchain.toml`. Then `npm ci` and `npx wrangler login`.
3. Make the stores. If one exists already, the command says so and changes nothing. If wrangler offers to change a config file, say no.

   ```sh
   npx wrangler d1 create sillylight-weather-staging --location weur
   npx wrangler kv namespace create sillylight-weather-cache-staging
   npx wrangler r2 bucket create sillylight-weather-files-staging --location weur
   npx wrangler queues create sillylight-weather-jobs-staging
   npx wrangler queues create sillylight-weather-dead-staging
   ```

   `--location` counts only the first time that a bucket name is used. A bucket made anywhere else, such as in the dashboard without a location, keeps that place even when it is deleted and made again. So `sillylight-weather-staging` is no longer usable as a bucket name.

4. Both `wrangler.api.jsonc` and `wrangler.jobs.jsonc` already have the ids of staging. For another installation, put the two ids that this printed in **both**: the D1 `database_id` and the KV `id`. They are not secret, so commit them.
5. Deploy, as below. If Cloudflare refuses because Analytics Engine is not turned on for the account, open the address in the message, turn it on and deploy again.
6. Only with a commercial Open-Meteo plan: give both Workers its host and key. Wrangler asks for each value, so that it stays out of the shell history. The outlook fails while a Worker has only one of the two.

   ```sh
   for file in wrangler.jobs.jsonc wrangler.api.jsonc; do
     npx wrangler secret put OPEN_METEO_HOST --env staging --config $file
     npx wrangler secret put OPEN_METEO_KEY --env staging --config $file
   done
   ```

   Without them the free service is used, which is for non-commercial use only. A bigger plan changes nothing until `CAPS` in `api/crates/providers/src/upstream.rs` is raised to match it: our own limit is half of the free one, enough for about 130 outlook squares of 0.25 degrees a day.
7. Point an uptime monitor at `/healthz`, every five minutes or so. **Nothing else tells you that something broke.** In the dashboard, Billing, Billable Usage, set a budget alert of $10. It sends an email and stops nothing. A spending *limit* stops every Worker in the account, the other project's too.

## Deploy

```sh
npm run deploy
```

It checks every name and id, builds, applies new database migrations, and deploys the jobs and then the API. If a check fails, nothing is deployed. Running it again does no harm. Jobs that are running finish on the old version.

### Before the app goes to the public: an address of our own

From Android 17 the app can hide the name of our server from whoever runs the network (Encrypted Client Hello). It takes a DNS record, which Cloudflare publishes for a domain in your account. Its documentation does not promise one for `workers.dev`.

1. Give the API Worker a custom domain, and in that domain, under SSL/TLS, Edge Certificates, set Encrypted ClientHello (ECH) to Enabled.
2. `dig +short HTTPS <the domain>` must show `ech=`. Without it the app works, and the name can be seen, as on older phones.

The phone's DNS server still learns the name, and so does the network unless the phone uses private DNS.

## Check

```sh
curl https://sillylight-weather-api-staging.<your subdomain>.workers.dev/healthz
curl "https://sillylight-weather-api-staging.<your subdomain>.workers.dev/v1/forecast?lat=51.48&lon=0.0"
```

A new installation fills up by itself. The clock starts at the first cron, which can take 15 minutes to come. The first two rows were measured against the live sources. The other two are worked out from how much each cron asks for.

| After | What works |
|---|---|
| 0 min | Every route answers. The forecast is a rough one from Open-Meteo and says so. `/healthz` is 503 |
| 5 min | The Met Office forecast. `/healthz` is 200 |
| 40 min | The first day in the receipts |
| 3 h | The whole fortnight in the receipts |

## Turn WeatherNext 3 off

1. Set `WN3_ENABLED` to `"false"` in **both** wrangler files. The deploy refuses if they differ.
2. `npm run deploy`

New answers leave it out from then on. The next cron starts deleting what is stored, up to 1,000 values a minute. Phones keep their last copy of the outlook until they ask again.

## Roll back

```sh
npx wrangler versions list --name sillylight-weather-api-staging
npx wrangler rollback <version id> --name sillylight-weather-api-staging
npx wrangler rollback <version id> --name sillylight-weather-jobs-staging
```

- **A version brings its own `WN3_ENABLED`.** Going back to one from before it was turned off turns WeatherNext 3 on again. Look first with `npx wrangler versions view <version id> --name <worker>`. If in doubt, `git revert` and deploy instead.
- The 100 newest versions are always kept.
- The database keeps its new migrations. So a migration may only add things, or older code stops working.
- Stored files that the older version cannot read count as missing and are made again.
- If the data itself is broken, `npx wrangler d1 time-travel restore sillylight-weather-staging --timestamp <time>` puts back any minute of the last 30 days. It also undoes every moment that people saved since.

To stop all background work without a deploy: `npx wrangler queues pause-delivery sillylight-weather-jobs-staging`, and later `resume-delivery`. Jobs wait for four days.

## Read the logs

```sh
npx wrangler tail sillylight-weather-jobs-staging
npx wrangler tail sillylight-weather-api-staging --search fault
```

The dashboard keeps them for seven days. Each line is JSON with an `event`: `request`, `job`, `fault` (with `what` and `error`), `panic`, or `dead` for a job that was given up. Lines never hold a place.

Jobs that were given up in the last 30 days:

```sh
npx wrangler d1 execute DB --remote --env staging --config wrangler.jobs.jsonc \
  --command "SELECT value, datetime(updated_at, 'unixepoch') AS at FROM states WHERE key LIKE 'jobs.dead.%' ORDER BY updated_at"
```

One now and then is nothing: the cron plans everything again until it is done. The same one every hour is a bug, or a source that changed its files.

## When `/healthz` is not 200

It watches five inputs, each with the age it may reach:

- the forecast, in three of its 18 parameters, 6 hours each: `temperature_at_screen_level`, `precipitation_accumulation-PT01H` (rain) and `wind_gust_at_10m_max-PT01H`. New files come every hour. Each parameter is loaded on its own, so one can be late alone.
- `gb.truth.radar`, 1 hour. A new frame comes every 15 minutes.
- `gb.truth.stations`, 6 hours since the end of the newest hour that a weather station was read for. An hour comes out about an hour after it ends, so 2 hours is normal.

It also counts two kinds of failure, which are fine up to a limit:

- `outlook.failures_in_a_row`, 5: requests to Open-Meteo. The pause after each one is twice as long as the last, so a sixth takes at least half an hour. One answer sets it back to 0, and so does a day in which nobody asks. Being told to wait because of a limit does not count.
- `jobs.dead_hours`, 6: hours of the last day in which a job was given up, however many. Nearly everything that is not done is planned again, at the latest three hours later. So a job that can never work reaches 7 within a day, and an outage of a few hours does not. The daily `tidy`, which deletes old moments, reports and installs, is planned once a day and never gets there.

| It says | What it means | What people see | What to do |
|---|---|---|---|
| `down` | The database does not answer | Errors | Look at cloudflarestatus.com |
| `degraded`, all five inputs late | The cron or the queue stands still | The last forecast with its age, for up to 12 hours. Then the rough one | Is delivery paused? A spending limit reached? Tail the jobs Worker for ten minutes: `fault` with `plan.*` or `cron` is ours |
| `degraded`, only the radar late | The Met Office is not publishing radar | No "raining now" | Wait. It heals by itself |
| `degraded`, only the stations late | Their files are late or changed | Receipts wait for a day. Then the radar speaks for the place, or nothing does | Tail the jobs Worker for `gb.truth`. `unreadable` means that the file format changed |
| `degraded`, one or more of the forecast's late | Its files are late or changed. If the others are on time, only half of each run is loaded | The last values with their age, for up to 12 hours. Then, without temperature or rain, the rough one. Without gusts, no jokes and the official warnings on top, because nobody can rule out a storm | Tail for `gb.spot`. `status` or `no answer` heals by itself. `unreadable` for some hours means that the file format changed |
| `degraded`, too many `outlook.failures_in_a_row` | Open-Meteo is down, or answers in a way that we cannot use | The last outlook with its age, or none at a new place | Tail both Workers for `outlook`. `status 5..`, `no answer` or `could not connect` heals by itself. `unreadable`, `implausible` or another status means that the answer changed |
| `degraded`, too many `jobs.dead_hours` | One kind of job fails again and again | Depends on the job | The query above says which kind. Tail the jobs Worker for its name to see why |
| `updated_at` is null | It has never arrived | The rough forecast | Normal for the first minutes |

After a job is mended, `jobs.dead_hours` takes up to a day to come down. To start again at 0:

```sh
npx wrangler d1 execute DB --remote --env staging --config wrangler.jobs.jsonc \
  --command "DELETE FROM states WHERE key LIKE 'jobs.dead_hour.%'"
```

It does **not** watch the other parameters, the laser scan, the daily `tidy` or a job that is given up now and then. Look at the query above and at the `fault` lines once a week.

## Is it getting slower?

`npm test` answers for what a change does. It fails when a request makes more calls to storage than the table in `tests/cost.test.ts` allows, when our own part of a forecast takes about four times the processor time, when the wasm grows past 6 MB, or when it takes long to start. Processor time is compared with what the same storage calls take, because milliseconds depend on the machine. That test only runs on Linux.

For the Workers that are running:

- **CPU time.** In the dashboard: Workers & Pages, the Worker, Metrics, CPU time. It shows P50 and P99 of all routes together. `workersInvocationsAdaptive` in the GraphQL API has the same as `quantiles { cpuTimeP50 cpuTimeP99 }`. In local tests on 25 December 2026 a forecast took about 30 ms, but more than half of that went into playing R2 and D1. Expect less.
- **Which code it is.** Workers & Pages, the Worker, Observability, then Flamegraph in the menu of views. Choose CPU and capture a profile. It only sees requests that arrive in those seconds, so ask for the forecast at a landmark meanwhile. Our functions have their Rust names.
- **Start-up time.** `npm run deploy` prints it. Cloudflare refuses a Worker that needs more than a second.

Do not go by `duration_ms` in our logs. Workers stop the clock while code runs, so it only grows when a request waits for storage or another service.

Leave traces off, and their OpenTelemetry export too. Spans hold outbound addresses and storage keys, which name places. To see what a request waits for, run `npm run dev` and open `/cdn-cgi/local/explorer` at the address that it prints. Those traces stay on your computer. Ask only for landmarks, because the calls to other services are real.

## What it costs

With nobody using it: inside the $5. It uses about a quarter of the included CPU time, and a few percent of everything else.

With 1,000 people a day who open the app three times, half of them with a widget: about $7. Reads from R2 come first, because a forecast needs 21 of them: 14 million a month, with 10 million included and $0.36 for each million after that. CPU time is about at its included 30 million ms, and another million costs 2 cents. The laser scan is kept to 40 GB, 45 cents a month.
