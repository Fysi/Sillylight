# Test fixtures

Small pieces of real files, at public landmarks, kept so the reader is tested offline against
what publishers actually serve. `.bin` files are zlib
over repeated `start u64, end u64, length u64, bytes`.

| File | What it proves | Credit |
|---|---|---|
| `phase5_edinburgh_castle.bin` | 0.5 m, 256 px LZW tiles | Crown copyright Scottish Government, SEPA and Fugro |
| `phase5_arthurs_seat.bin` | an 8 m overview that inherits its position | as above |
| `england_greenwich.bin` | index at the end of the file, no-data -3.4e38 | (c) Environment Agency copyright and/or database right 2022, OGL v3 |
| `glo30_lands_end.bin` | deflate, predictor 3, pixel-is-point | Copernicus DEM GLO-30, DLR and Airbus, provided under COPERNICUS by the EU and ESA |
| `nrel_spa_2000_2100.csv` | NREL `spa.c` output, via the MIT `solar-positioning` crate | NREL |

The heights the tests assert were read by a separate Python script that shares no code with this crate.
Credits and licences: `fixtures/ATTRIBUTION.md`.
