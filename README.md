# Sillylight

A UK weather API and Android app that says how sure it is, marks its own homework in public, and knows where the sun falls in your garden.

![Four screens of the app: Now, Patch, Moments and Receipts](docs/screens.png)

*The app on invented weather. The garden scan is the real one of the Royal Observatory in Greenwich, © Environment Agency 2022, OGL v3.*

- **Now.** One sentence about what will happen and how likely it is, over a sky drawn from the forecast that you can drag through the day. Dry British wit, or plain words if you prefer. It drops the jokes by itself when the weather is dangerous or our numbers are old.
- **Patch.** Drop a pin on your garden. The government's laser scans give its real skyline, so you see where the shade goes, where to put the chair and when the sun comes back after winter.
- **Moments.** Pick an afternoon that matters. From two weeks out you see 133 versions of it, side by side, from three forecast models. As the day gets closer they start to agree.
- **Receipts.** What we said the evening before, against what a rain gauge or the radar measured. The worst miss is at the top.

**State:** the API runs on a staging server, `https://sillylight-weather-api-staging.theashtons.workers.dev`, and the app uses it. Neither is released. There are no official weather warnings in it until it has a Met Office key, and it says so.

## Run it

You need Rust (the version in `rust-toolchain.toml` installs itself), Node 22.19 and, for the app, JDK 21 with Android SDK platform 37.1.

```sh
npm --prefix api/worker ci
npm --prefix api/worker run dev      # the API on http://localhost:8787, with real weather
curl 'http://localhost:8787/v1/forecast?lat=51.48&lon=0.0'
```

```sh
cd android
./gradlew installDebug -PsillylightApi=http://10.0.2.2:8787   # the app in an emulator, on that API
adb shell pm grant app.sillylight.debug android.permission.ACCESS_LOCAL_NETWORK   # Android 17 needs it for that
./gradlew installDebug -PsillylightApi=fixtures               # the app without a server, on invented weather
```

`./verify` runs every check that CI runs. `./verify api` and `./verify android` do half each.

## Find your way

| | |
|---|---|
| [`docs/design.md`](docs/design.md) | What it does and why. If the code disagrees, one of them has a bug |
| [`docs/running.md`](docs/running.md) | Setting it up on Cloudflare, deploying, and what to do when it is unwell |
| [`api/openapi.json`](api/openapi.json) | The API |
| `api/crates` | The Rust code. The table in the design says which crate does what |
| `api/worker` | The thin layer that puts it on Cloudflare Workers |
| `android` | The app, in Kotlin and Compose |
| [`fixtures/ATTRIBUTION.md`](fixtures/ATTRIBUTION.md) | Where recorded data came from and its licence |

Another country is one more crate next to `region-gb`, and another language one more next to `locale-en-gb`.

## Whose weather it is

Forecasts, rain radar and measurements come from the Met Office's open data (CC BY-SA 4.0). The two-week outlook blends ECMWF, NOAA and Google WeatherNext 3 by way of Open-Meteo. Garden scans come from the Environment Agency, the Scottish Remote Sensing Portal and Copernicus. Every reply lists its sources with the credit that each asks for, and what was changed.

No accounts, no adverts, no tracking. The exact position of a garden is used to answer one request, and our server never stores or logs it.
