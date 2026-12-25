#!/usr/bin/env python3
"""Lists which laser scans exist, for region-gb to compile in. Run it when a publisher adds files.

    python3 api/scripts/build_scan_index.py scotland api/crates/region-gb/assets/srsp_index.bin
    python3 api/scripts/build_scan_index.py england api/crates/region-gb/src/lidar/england_index.bin

`england` needs `pip install pyproj` and takes six minutes: the Environment Agency allows a crawler ten requests
a minute.

Both files are zlib over variable-length integers, seven bits at a time. A list of tiles is a count, then for
each tile in order the step from the last id. An id is (row * 1000 + col) * 2, plus 1 when there is a ground model
too; rows and columns count tiles from the grid origin. Scotland has one list for each survey. England has one,
and after each id the first and last year flown, less 2000, or two zeros where the catalogue does not say.
"""
import json
import re
import sys
import time
import urllib.parse
import urllib.request
import zlib

LETTERS = "ABCDEFGHJKLMNOPQRSTUVWXYZ"

BUCKET = "https://srsp-open-data.s3.eu-west-2.amazonaws.com/"
# Newest first, with the size of a tile in metres. `survey.rs` has the same order.
SURVEYS = [
    ("national-lidar-programme", 1000),
    ("coastal/coastal-2025-2026", 1000),
    ("phase-6", 5000),
    ("phase-5", 5000),
    ("phase-4", 5000),
    ("phase-3", 5000),
    ("phase-2", 10000),
    ("phase-1", 10000),
]

SEARCH = "https://environment.data.gov.uk/tiles/collections/survey/search"
SURFACE, GROUND = "lidar_composite_first_return_dsm", "lidar_composite_dtm"
# The surface composite is made of these flights, up to the year of the edition.
FLIGHTS = "national_lidar_programme_first_return_dsm"
EDITION = 2022


def corner(name):
    """South-west corner in metres of `NT27`, `NT27SE`, `NT2673` or `TQ3575`."""
    a, b = LETTERS.index(name[0]), LETTERS.index(name[1])
    east, north = ((a - 2) % 5) * 5 + b % 5, 19 - (a // 5) * 5 - b // 5
    digits, quarter = re.fullmatch(r"(\d+)([NS][EW])?", name[2:]).groups()
    half = len(digits) // 2
    unit = 10 ** (5 - half)
    east = east * 100_000 + int(digits[:half]) * unit
    north = north * 100_000 + int(digits[half:]) * unit
    if quarter:
        east += 5000 * (quarter[1] == "E")
        north += 5000 * (quarter[0] == "N")
    return east, north


def in_orkney(name):
    """Left out of the first version: see docs/design.md. Caithness ends at 977 km, Fair Isle starts at 1,069."""
    return 980_000 <= corner(name)[1] < 1_060_000


def tile_id(name, size, has_ground):
    east, north = corner(name)
    assert east % size == 0 and north % size == 0, name
    return (north // size * 1000 + east // size) * 2 + has_ground


def varint(value):
    out = b""
    while value > 127:
        out += bytes([value & 127 | 128])
        value >>= 7
    return out + bytes([value])


def pack(rows):
    """`rows` are tuples that start with a tile id."""
    out, last = varint(len(rows)), 0
    for tile, *facts in sorted(rows):
        out += varint(tile - last) + b"".join(map(varint, facts))
        last = tile
    return out


def bucket_names(folder):
    """Tile names of the GeoTIFFs in one folder of the Scottish bucket."""
    query, names = {"list-type": "2", "prefix": folder}, set()
    while True:
        with urllib.request.urlopen(BUCKET + "?" + urllib.parse.urlencode(query), timeout=60) as reply:
            page = reply.read().decode()
        names.update(re.findall(r"<Key>[^<]*/([A-Z]{2}\d+[NSEW]{0,2})_[^/<]*\.tif</Key>", page))
        more = re.search(r"<NextContinuationToken>([^<]*)<", page)
        if not more:
            return names
        query["continuation-token"] = more[1]


def scotland():
    out = b""
    for survey, size in SURVEYS:
        surface, ground = (bucket_names(f"lidar/{survey}/{kind}/27700/gridded/") for kind in ("dsm", "dtm"))
        rows = [(tile_id(name, size, name in ground),) for name in surface if not in_orkney(name)]
        print(survey, len(rows), "tiles,", sum(row[0] & 1 for row in rows), "with ground")
        out += pack(rows)
    return out


def catalogue(east, north, to_degrees):
    """Everything the Agency holds in one 100 km square."""
    far = 100_000
    ring = [(0, 0), (far, 0), (far, far), (0, far), (0, 0)]
    shape = {"type": "Polygon", "coordinates": [[to_degrees(east + e, north + n) for e, n in ring]]}
    request = urllib.request.Request(SEARCH, json.dumps(shape).encode(), {"content-type": "application/geo+json"})
    with urllib.request.urlopen(request, timeout=120) as reply:
        found = json.load(reply)
    assert found["count"] == len(found["results"]), "the catalogue has started to page its answers"
    return found["results"]


def england():
    from pyproj import Transformer

    to_degrees = Transformer.from_crs("EPSG:27700", "EPSG:4326", always_xy=True).transform
    surface, ground, years = set(), set(), {}
    for square in range(49):
        for found in catalogue(square % 7 * 100_000, square // 7 * 100_000, to_degrees):
            name, product, year = found["tile"]["id"], found["product"]["id"], int(found["year"]["id"])
            if product == FLIGHTS and year <= EDITION:
                years.setdefault(name, set()).add(year)
            elif (year, found["resolution"]["id"]) == (EDITION, "1"):
                {SURFACE: surface, GROUND: ground}.get(product, set()).add(name)
        time.sleep(7)
    flown = {name: years.get(name, {2000}) for name in surface}
    rows = [(tile_id(n, 5000, n in ground), min(y) - 2000, max(y) - 2000) for n, y in flown.items()]
    print(len(rows), "squares,", sum(row[0] & 1 for row in rows), "with ground,", sum(not row[2] for row in rows),
          "without a year")
    return pack(rows)


if __name__ == "__main__":
    _, which, path = sys.argv
    packed = zlib.compress({"scotland": scotland, "england": england}[which](), 9)
    with open(path, "wb") as out:
        out.write(packed)
    print(len(packed), "bytes")
