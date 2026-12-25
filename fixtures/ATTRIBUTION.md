# Recorded data in this repo

Every file here came from a public source and is republished under its licence. All places are public landmarks.

| Files | Source | Licence and credit |
|---|---|---|
| `api/crates/metoffice/fixtures/` | Met Office open data on AWS: blended spot forecasts, MOGREPS-UK, land observations, radar composite | British Crown copyright, the Met Office, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Some files are cut to 28 sites or three landmarks |
| `api/crates/providers/tests/fixtures/` | [Open-Meteo](https://open-meteo.com/) ensemble API; `SOURCES.md` there says what each file is | Weather data by Open-Meteo.com, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Models: `uk_*` Met Office, British Crown copyright, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/); ECMWF, CC BY 4.0; NOAA NCEP, public domain |
| `api/crates/patch/tests/fixtures/phase5_*` | Scottish Remote Sensing Portal, LiDAR phase 5 | Crown copyright Scottish Government, SEPA and Fugro, [OGL v3](https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/) |
| `api/crates/patch/tests/fixtures/england_greenwich.bin` | Environment Agency LIDAR Composite 2022 | © Environment Agency copyright and/or database right 2022. All rights reserved. OGL v3 |
| `api/crates/patch/tests/fixtures/glo30_lands_end.bin` | Copernicus DEM GLO-30 | Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved |
| `api/crates/patch/tests/fixtures/nrel_spa_2000_2100.csv` | Output of NREL's `spa.c`, by way of the MIT-licensed `solar-positioning` crate | NREL |
| `api/crates/region-gb/assets/ostn15_5km.bin`, `api/crates/region-gb/tests/fixtures/os_ostn15_points.csv` | Ordnance Survey OSTN15, thinned to 5 km | © Ordnance Survey and the Ministry of Defence 2016, BSD licence in `OSTN15_LICENSE.txt` |
| `api/crates/region-gb/assets/srsp_index.bin` | Our own list of which Scottish scans exist | None needed |
| `api/crates/region-gb/assets/places.tsv` | [GeoNames](https://www.geonames.org/), by way of `cities500.json` in the `geonamescache` 3.0.2 package. Sorted, shortened and given longer names where one could mean several places, by `api/scripts/places.py` | GeoNames, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) |
| `api/crates/region-gb/assets/places_mask.bin` | [Natural Earth](https://www.naturalearthdata.com/) 1:10m countries, turned into a coarse mask by `api/scripts/places.py` | Public domain. Made with Natural Earth |
| `api/crates/region-gb/src/lidar/england_index.bin` | Our own list of which Environment Agency 5 km squares exist and the years they were flown, from the Agency's survey catalogue | None needed |
| `api/crates/region-gb/tests/fixtures/glo30_arthurs_seat.tif` | Copernicus DEM GLO-30, cut to 4 km around Holyrood Park | Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved |
| `api/crates/region-gb/tests/fixtures/stations_20261224.psv.gz` | Met Office UK land observations on AWS, 08:00 to 20:00 UTC on 24 December 2026: every minute at St James's Park, the Royal Botanic Garden Edinburgh, Whitechurch, Leeming, Usk and Aonach Mor. Each file keeps its rows and has only the columns we read | British Crown copyright 2024-2025, the Met Office, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) |
| `api/crates/engine/tests/fixtures/greenwich_20261225T0945Z.json` | Met Office blended probabilistic spot forecasts on AWS, the site at the Royal Observatory, run of 09:45 UTC on 25 December 2026. Rewritten as our own JSON | British Crown copyright, the Met Office, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) |
| `android/fixtures/greenwich-preview.json`, `greenwich-patch.json`, `greenwich-december.json` and `greenwich-march.json`, `android/core/src/test/resources/greenwich-lit-pct.csv` | What our own API made of the Environment Agency LIDAR Composite 2022 (heights and skylines) and Copernicus DEM GLO-30 (hills beyond 500 m) at the Royal Observatory in Greenwich | © Environment Agency copyright and/or database right 2022. All rights reserved. OGL v3. Produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved |

The WeatherNext 3 numbers in the provider's tests are invented. No real value is in this repo, and none may be added.

The AWS Open Data Registry entry for the Scottish scans gives them OGL v3. We have not found the exact credit wording for surveys other than phase 5, so nothing else from them is republished here.
