Recorded from https://ensemble-api.open-meteo.com on 25 December 2026 for the quarter-degree square of the Royal
Observatory in Greenwich (51.50, 0.00), unedited except `aifs_wind.json`, which is a subset. Weather data by
Open-Meteo.com (CC BY 4.0).

| Files | Recorded (UTC) | What |
|---|---|---|
| `means.json` | 12:17 | Means and spreads from ECMWF (CC BY 4.0) and NCEP |
| `rain.json` | 12:17 | Six-hour rain of all 133 ECMWF (CC BY 4.0) and NCEP members |
| `uk_detail.json` | 12:20 | Met Office 2 km ensemble mean and spread (CC BY-SA 4.0) |
| `uk_rain.json` | 12:17 | Hourly rain of 18 Met Office global members (CC BY-SA 4.0) |
| `run_*.json` | 12:17 to 12:19 | When each model last ran. The one for WeatherNext 3 has times and a grid, and no forecast |
| `aifs_wind.json` | 09:53 to 10:13 | Wind of 51 ECMWF AIFS members beside their mean (CC BY 4.0) |
| `err_*` | 09:53 to 10:13 | Refusals. The 429 is from api.open-meteo.com |

No WeatherNext 3 value is here. The tests make up their own, in `tests/service/fake.rs`.
