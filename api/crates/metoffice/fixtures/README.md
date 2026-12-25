# Fixtures

Real Met Office data. Nothing here is made up.

- `http/`: responses exactly as received. `index.jsonl` has each URL, range, status and retrieval time (UTC).
  Record more with `SL_RECORD=fixtures/http cargo run --example live -- ...`.
- `spot/`: `temperature_full.nc` is an untouched original. The others were cut to 28 sites and re-encoded with netCDF4,
  keeping every value, attribute, filter and dimension order. `index.json` has the source URL, retrieval time,
  SHA-256 and the values an independent reader (h5py) finds.

British Crown copyright, the Met Office, licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/deed.en). Site subsets are a modification.
