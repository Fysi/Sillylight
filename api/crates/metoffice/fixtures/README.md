# Fixtures

Real Met Office data. Nothing here is made up.

- `http/`: whole responses exactly as received. `index.jsonl` has each URL, status and retrieval time (UTC).
- `spot/`: `temperature_full.nc` is an untouched original. The others were cut to 28 sites and re-encoded with netCDF4,
  keeping every value, attribute, filter and dimension order. `index.json` has the source URL, retrieval time,
  SHA-256 and the values an independent reader (h5py) finds.
  `listing.tsv` says which files the two spot buckets held for the parameters we load, from 07:45 on 24 December to
  10:30 on 25 December 2026: product, parameter, base time, when the last of them was published, and the valid times in
  hours after the hour of the base time. Listings of 212 folders were reduced to it.
- `ensemble/`: rain for one hour from six MOGREPS-UK runs in a row. In each file the chunks away from the Royal
  Observatory in Greenwich, Edinburgh Castle and Manchester Central Library were overwritten with zeros, and the file
  was compressed with zlib. `index.json` has the source URL, retrieval time and the values h5py finds.

Tests change the times inside some of these files to stand for other hours. They never change a value.

British Crown copyright, the Met Office, licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/deed.en). Subsets are a modification.
