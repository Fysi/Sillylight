"""Builds the bundled list of British places, and the mask that says where Britain stops.

    pip download geonamescache==3.0.2    # its data/cities500.json is GeoNames, CC BY 4.0
    curl -O https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_admin_0_countries.geojson
    pip install numpy scipy shapely
    python3 -I api/scripts/places.py cities500.json ne_10m_admin_0_countries.geojson

It writes `places.tsv` and `places_mask.bin` into `api/crates/region-gb/assets/`.
"""

import json
import math
import pathlib
import sys
from collections import defaultdict

import numpy as np
import shapely
from scipy.spatial import cKDTree
from shapely.geometry import shape

ASSETS = pathlib.Path(__file__).resolve().parents[1] / "crates/region-gb/assets"
NATIONS = {"ENG": "England", "SCT": "Scotland", "WLS": "Wales", "NIR": "Northern Ireland"}
# The box in `region-gb/src/lib.rs`, in hundredths of a degree.
SOUTH, NORTH, WEST, EAST = 4980, 6095, -870, 180
EARTH_KM = 6371.0
# How far out to sea the forecast still answers.
SEA_KM = 25
# A cell reaches 0.7 km from its middle, so some British homes are in cells whose middle is in Ireland.
BORDER_KM = 1
# Closer than this, two places have much the same weather.
SAME_WEATHER_KM = 20


def unit_vectors(lat, lon):
    lat, lon = np.radians(lat), np.radians(lon)
    return np.stack([np.cos(lat) * np.cos(lon), np.cos(lat) * np.sin(lon), np.sin(lat)], -1)


def mask(countries):
    """True where a cell is within reach of British land and not clearly nearer to Ireland or France."""
    lon, lat = np.meshgrid(np.arange(WEST, EAST + 1) / 100, np.arange(SOUTH, NORTH + 1) / 100)
    cells = unit_vectors(lat, lon)

    def distance_km(codes):
        land = np.zeros(lat.shape, bool)
        for feature in countries["features"]:
            if feature["properties"]["ADM0_A3"] in codes:
                outline = shape(feature["geometry"])
                shapely.prepare(outline)
                land |= shapely.contains_xy(outline, lon, lat)
        chord, _ = cKDTree(cells[land]).query(cells)
        return 2 * EARTH_KM * np.arcsin(chord / 2)

    british, foreign = distance_km({"GBR", "IMN"}), distance_km({"IRL", "FRA"})
    return (british <= SEA_KM) & (british <= foreign + BORDER_KM)


def pack(covered):
    """For each row from the south: how many times it changes between out and in. Then the columns where it does."""
    changes = [np.flatnonzero(np.diff(row.astype(np.int8), prepend=0)) for row in covered]
    counts = np.array([len(c) for c in changes])
    assert counts.max() < 256
    return counts.astype(np.uint8).tobytes() + np.concatenate(changes).astype("<u2").tobytes()


def hundredths(degrees):
    return math.floor(degrees * 100 + 0.5)


def other_names(row, nation):
    """Welsh, Gaelic, Irish and Manx names are among these, but nothing says which they are. English places keep
    only their name: theirs are nearly all transcriptions, as are the ones that start with a small letter."""
    if nation == "England":
        return []
    latin = {n for n in row["alternatenames"] if n[:1].isupper() and all(ord(c) < 0x250 for c in n)}
    codes = {n for n in latin if len(n) == 3 and n.isupper()}
    return sorted(latin - codes - {row["name"]})


def spoken(name):
    """The same for names that sound the same."""
    words = name.lower().replace("'", "").replace(".", "").replace("-", " ").split()
    return " ".join("st" if w == "saint" else w for w in words)


def gazetteer(cities, covered):
    places = []
    for row in cities.values():
        nation = "Isle of Man" if row["countrycode"] == "IM" else NATIONS.get(row["admin1code"])
        lat, lon = hundredths(row["latitude"]), hundredths(row["longitude"])
        if row["countrycode"] in ("GB", "IM") and nation and SOUTH <= lat <= NORTH and WEST <= lon <= EAST:
            assert covered[lat - SOUTH, lon - WEST], row["name"]
            name = row["name"].replace("’", "'")
            places.append((row["population"], row["geonameid"], name, nation, lat, lon, other_names(row, nation)))
    places.sort(key=lambda p: (-p[0], p[1]))

    # By name, and by the words that a longer name starts with.
    called = defaultdict(list)
    for place in places:
        words = spoken(place[2]).split()
        for n in range(1, len(words) + 1):
            called[" ".join(words[:n])].append(place)
    for place in places:
        _, _, name, nation, lat, lon, others = place
        rivals = [p for p in called[spoken(name)] if p is place or could_be_meant(p, place)]
        yield "\t".join([name, label(place, rivals, places), nation, str(lat), str(lon), *others])


def apart_km(a, b):
    east = (a[5] - b[5]) * math.cos(math.radians(b[4] / 100))
    return math.hypot(a[4] - b[4], east) * 1.112


def could_be_meant(other, place):
    """Whether somebody who says the name of `place` may mean `other`: it has the same name, or it is bigger, far away
    and called that for short, as Newcastle upon Tyne is. `other` starts with the name of `place`."""
    bigger = (-other[0], other[1]) < (-place[0], place[1])
    return spoken(other[2]) == spoken(place[2]) or bigger and apart_km(other, place) > SAME_WEATHER_KM


def label(place, rivals, places):
    """Nothing, or a longer name where it could be taken for another place."""
    _, _, name, nation, *_ = place
    if len(rivals) == 1:
        return ""
    if place is next(p for p in rivals if p[3] == nation):
        return f"{name}, {nation}"
    for reach_km in (20, 40, 80):
        for bigger in places:  # biggest first
            if spoken(bigger[2]) != spoken(name) and apart_km(bigger, place) <= reach_km:
                return f"{name} near {bigger[2]}, {nation}"
    raise ValueError(name)


def main(cities_file, countries_file):
    covered = mask(json.loads(pathlib.Path(countries_file).read_text("utf-8")))
    (ASSETS / "places_mask.bin").write_bytes(pack(covered))
    rows = list(gazetteer(json.loads(pathlib.Path(cities_file).read_text("utf-8")), covered))
    (ASSETS / "places.tsv").write_text("\n".join(rows) + "\n", "utf-8")
    print(f"{len(rows)} places, {covered.sum()} cells")


if __name__ == "__main__":
    main(*sys.argv[1:])
