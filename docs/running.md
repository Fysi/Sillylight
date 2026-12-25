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
   npx wrangler r2 bucket create sillylight-weather-staging --location weur
   npx wrangler queues create sillylight-weather-jobs-staging
   npx wrangler queues create sillylight-weather-dead-staging
   ```

4. Put the two ids that this printed in place of `not-created-yet`, in **both** `wrangler.api.jsonc` and `wrangler.jobs.jsonc`: the D1 `database_id` and the KV `id`. They are not secret, so commit them.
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

It watches three things: the temperature and the rain chance from the Met Office (6 hours each) and the radar (1 hour).

| It says | What it means | What people see | What to do |
|---|---|---|---|
| `down` | The database does not answer | Errors | Look at cloudflarestatus.com |
| `degraded`, all three late | The cron or the queue stands still | The last forecast with its age, for up to 12 hours. Then the rough one | Is delivery paused? A spending limit reached? Tail the jobs Worker for ten minutes: `fault` with `plan.*` or `cron` is ours |
| `degraded`, only the radar late | The Met Office is not publishing radar | No "raining now" | Wait. It heals by itself |
| `degraded`, temperature or rain late | The forecast files are late or changed | As with all three | Tail for `gb.spot`. `status` or `timeout` heals by itself. `unreadable` for some hours means that the file format changed |
| `updated_at` is null | It has never arrived | The rough forecast | Normal for the first minutes |

It does **not** watch the outlook (Open-Meteo), the weather stations, the laser scan or the jobs that were given up. Look at the query above and at the `fault` lines once a week.

## What it costs

With nobody using it: inside the $5. It uses about a quarter of the included CPU time, and a few percent of everything else.

With 1,000 people a day who open the app three times, half of them with a widget: about $7. Reads from R2 come first, because a forecast needs 21 of them: 14 million a month, with 10 million included and $0.36 for each million after that. CPU time is about at its included 30 million ms, and another million costs 2 cents. The laser scan is kept to 40 GB, 45 cents a month.
