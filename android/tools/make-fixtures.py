#!/usr/bin/env python3
"""Writes android/fixtures, the replies that the app's tests, photographs and `fixtures` build run on.

Everything is invented: the weather, the garden and its scan. The place is the Royal Observatory in Greenwich and the
clock says 09:12 on 25 December 2026. `FixtureTest` checks every file against api/openapi.json.

Run it from anywhere: python3 android/tools/make-fixtures.py
"""

import base64
import datetime as dt
import json
import math
import pathlib
import struct
import zlib

OUT = pathlib.Path(__file__).resolve().parent.parent / "fixtures"
NOW = dt.datetime(2026, 12, 25, 9, 12, tzinfo=dt.timezone.utc)
MIDNIGHT = NOW.replace(hour=0, minute=0)
LAT, LON = 51.4779, -0.0015
CELL = {"lat": 51.48, "lon": 0.0}
ZONE = "Europe/London"  # The same as UTC until 28 March 2027.
HOUR = dt.timedelta(hours=1)
DAY = dt.timedelta(days=1)


def utc(at):
    return at.strftime("%Y-%m-%dT%H:%M:%SZ")


def window(start, end):
    return {"from": utc(start), "to": utc(end)}


def say(text, plain):
    return {"text": text, "plain": plain}


def source(id, name):
    return {
        "id": id,
        "name": name,
        "url": f"https://example.com/{id}",
        "class": "open",
        "licence": "None. This is invented.",
        "licence_url": "https://example.com/licence",
        "credit": f"{name}: made up for testing. Not real weather.",
        "modified": True,
    }


FORECAST = source("example-forecast", "Example forecast")
MODELS = source("example-models", "Example world models")
RADAR = source("example-radar", "Example radar")
GAUGE = source("example-gauge", "Example rain gauge")
SCAN = source("example-scan", "Example garden scan")


def around(middle, spread, digits=1, low=None, high=None):
    """A range with its middle in the middle."""
    values = [middle + spread * k for k in (-1.28, -0.67, 0, 0.67, 1.28)]
    if low is not None:
        values = [max(low, v) for v in values]
    if high is not None:
        values = [min(high, v) for v in values]
    return dict(zip(("p10", "p25", "p50", "p75", "p90"), (round(v, digits) for v in values)))


# The weather, by hours since midnight on Christmas Day. Dry until teatime, a wet night, a bright cold Boxing Day
# afternoon, then unsettled.
RAIN = {0: 5, 14: 10, 15: 15, 16: 35, 17: 60, 18: 80, 19: 85, 20: 85, 21: 75, 22: 70, 23: 65, 24: 60, 25: 45, 27: 30, 29: 15,
        32: 5, 50: 10, 58: 40, 62: 65, 66: 40, 72: 20, 80: 10, 96: 30, 104: 55, 110: 30, 120: 15}
CLOUD = {0: 35, 6: 30, 9: 40, 12: 65, 15: 90, 18: 100, 26: 95, 31: 60, 34: 20, 42: 15, 50: 45, 58: 95, 70: 80, 84: 50, 100: 90,
         120: 60}
TEMPERATURE = {0: 1.5, 7: 0.5, 9: 2, 13: 7, 16: 7, 20: 9, 26: 8, 31: 4, 37: 6, 42: 1, 55: 0, 61: 7, 72: 6, 85: 9, 96: 5, 109: 8,
               120: 4}
WIND = {0: 2, 9: 3, 15: 6, 20: 10, 27: 8, 34: 4, 48: 3, 60: 8, 72: 6, 96: 5, 120: 4}
WIND_FROM = {0: 180, 15: 200, 26: 250, 36: 320, 50: 200, 72: 230, 120: 270}


def at(curve, hour):
    """Straight lines between the points of a curve."""
    marks = sorted(curve)
    before = max(m for m in marks if m <= hour)
    after = min((m for m in marks if m >= hour), default=before)
    if after == before:
        return curve[before]
    return curve[before] + (curve[after] - curve[before]) * (hour - before) / (after - before)


def fives(percent):
    return int(min(95, max(5, 5 * round(percent / 5))))


def sun(when):
    """The same formula as SunPosition.kt."""
    days = (when - dt.datetime(2000, 1, 1, 12, tzinfo=dt.timezone.utc)).total_seconds() / 86400
    anomaly = math.radians(357.528 + 0.9856003 * days)
    along = math.radians(280.460 + 0.9856474 * days + 1.915 * math.sin(anomaly) + 0.020 * math.sin(2 * anomaly))
    tilt = math.radians(23.439 - 0.0000004 * days)
    declination = math.asin(math.sin(tilt) * math.sin(along))
    ascension = math.atan2(math.cos(tilt) * math.sin(along), math.cos(along))
    turn = math.radians(280.46061837 + 360.98564736629 * days + LON) - ascension
    lat = math.radians(LAT)
    altitude = math.asin(math.sin(lat) * math.sin(declination) + math.cos(lat) * math.cos(declination) * math.cos(turn))
    azimuth = math.atan2(math.sin(turn), math.cos(turn) * math.sin(lat) - math.tan(declination) * math.cos(lat))
    return math.degrees(altitude), (math.degrees(azimuth) + 180) % 360


def sunrise_and_sunset(day):
    """To the nearest minute, for the top of the sun with ordinary refraction."""
    up = [m for m in range(24 * 60) if sun(day + dt.timedelta(minutes=m))[0] > -0.833]
    return day + dt.timedelta(minutes=up[0]), day + dt.timedelta(minutes=up[-1] + 1)


def forecast():
    hours = []
    for h in range(9, 129):
        wind, wet = at(WIND, h), h / 120
        hours.append({
            "at": utc(MIDNIGHT + h * HOUR),
            "temp_c": around(at(TEMPERATURE, h), 0.5 + 1.5 * wet),
            "feels_c": around(at(TEMPERATURE, h) - 0.4 * wind, 0.7 + 1.6 * wet),
            "rain_pct": fives(at(RAIN, h)),
            "snow_pct": 5,
            "lightning_pct": 5,
            "wind_ms": around(wind, 0.8 + wet, low=0),
            "gust_ms": around(1.7 * wind, 1.2 + wet, low=0),
            "wind_from_deg": round(at(WIND_FROM, h)),
            "cloud_pct": around(at(CLOUD, h), 10 + 12 * wet, digits=0, low=0, high=100),
            "humidity_pct": around(82, 4, digits=0, low=0, high=100),
            "visibility_m": around(14000, 4000, digits=0, low=100),
            "pressure_hpa": round(1018 - 0.6 * min(h, 24) + 0.2 * max(0, h - 24), 1),
            "uv": 0.5 if 11 <= h % 24 <= 13 else 0.0,
        })
    days = []
    for d in range(5):
        start = MIDNIGHT + d * DAY
        rises, sets = sunrise_and_sunset(start)
        temperatures = [at(TEMPERATURE, h) for h in range(24 * d, 24 * d + 24)]
        days.append({
            "date": start.date().isoformat(),
            **window(start, start + DAY),
            "low_c": round(min(temperatures)),
            "high_c": round(max(temperatures)),
            "rain_pct": fives(max(at(RAIN, h) for h in range(24 * d, 24 * d + 24)) + 5),
            "snow_pct": 5,
            "sunrise": utc(rises),
            "sunset": utc(sets),
        })
    return {
        "region": "gb",
        "cell": CELL,
        "time_zone": ZONE,
        "site": {"name": "Greenwich Park", "distance_km": 0.4, "altitude_m": 44.0},
        "issued_at": utc(NOW.replace(hour=8, minute=0)),
        "oldest_at": utc(NOW.replace(hour=6, minute=0)),
        "valid_until": utc(NOW.replace(hour=16, minute=0)),
        "calibrated": True,
        "mood": "witty",
        "official_first": False,
        "headline": say("Dry for the new bike, wet for the washing up.", "Dry until about 5pm, then rain."),
        "chance": {"pct": 85, "of": "rain", "window": window(MIDNIGHT + 17 * HOUR, MIDNIGHT + 26 * HOUR)},
        "beside": [
            say("Rain wants to join in at about 5pm and stay until tomorrow.",
                "Rain is likely from about 5pm until the early morning."),
            say("9 degrees at best. The jumper stays on.", "The highest temperature is 9 degrees."),
        ],
        "track_record": say("We called this sort of thing right 6 times out of the last 8. We remember the other 2.",
                            "Forecasts like this one were right 6 times out of 8."),
        "warnings": {
            "status": "clear",
            "active": [],
            "checked_at": utc(NOW.replace(minute=5)),
            "url": "https://weather.metoffice.gov.uk/warnings-and-advice/uk-warnings",
        },
        "days": days,
        "hours": hours,
        "missing": [],
        "sources": [FORECAST],
    }


def outlook():
    parts = []
    for n in range(56):
        h = 6 + 6 * n
        start = MIDNIGHT + h * HOUR
        far = max(0, h - 120)
        season = 5 + 3 * math.sin(h / 37)
        middle = at(TEMPERATURE, h) if h <= 120 else season
        spread = 1 + min(3, h / 100)
        parts.append({
            **window(start, start + 6 * HOUR),
            "low_c": round(middle - spread),
            "high_c": round(middle + spread),
            "rain_pct": fives(at(RAIN, h) if h <= 120 else 35 + 20 * math.sin(far / 23)),
            "cloud_pct": 10 * round((at(CLOUD, h) if h <= 120 else 65 + 20 * math.sin(far / 31)) / 10),
            "wind_ms": round(at(WIND, h) if h <= 120 else 5 + 2 * math.sin(far / 19)),
            "systems": 4 if h <= 240 else 3,
        })
    return {
        "time_zone": ZONE,
        "issued_at": utc(MIDNIGHT),
        "mood": "witty",
        "second_opinion": say("The other models agree about the rain. It happens.", "Other models also expect rain this evening."),
        "includes_weathernext": False,
        "parts": parts,
        "missing": [],
        "sources": [MODELS],
    }


def answers(patch):
    on = lambda a, b: window(MIDNIGHT + a * HOUR, MIDNIGHT + b * HOUR)
    return {
        "time_zone": ZONE,
        "mood": "witty",
        "oldest_at": utc(NOW.replace(hour=6, minute=0)),
        "calibrated": True,
        "answers": [
            {
                "kind": "washing",
                "label": "rule_of_thumb",
                "line": say("Out by 10, in by 3. It will be less wet, which is not the same as dry.",
                            "Best between 10am and 3pm. It will not dry fully."),
                "window": on(10, 15),
                "used_patch": patch,
                "missing": [],
            },
            {
                "kind": "windscreen",
                "label": "good_estimate",
                "line": say("Tonight is milder than last night. The scraper gets Boxing Day off.",
                            "Frost on the windscreen is less likely than last night."),
                "window": on(22, 32),
                "used_patch": patch,
                "missing": [],
            },
            {
                "kind": "driest_hour",
                "label": "good_estimate",
                "line": say("Walk it off at 1pm. After that you are walking it off in the rain.",
                            "The driest hour to go out is from 1pm."),
                "window": on(13, 14),
                "used_patch": False,
                "missing": [],
            },
        ],
        "sources": [FORECAST] + ([SCAN] if patch else []),
    }


def sky():
    altitude, bearing = sun(NOW)
    rises, sets = sunrise_and_sunset(MIDNIGHT)
    return {
        "time_zone": ZONE,
        "mood": "witty",
        "sun": {"altitude_deg": round(altitude, 2), "bearing_deg": round(bearing, 2), "rises": utc(rises), "sets": utc(sets)},
        "live": {"cloud_pct": 40.0, "rain_mm_h": 0.0, "snow_pct": 0, "wind_ms": 3.0, "wind_from_deg": 180.0, "visibility_m": 14000.0},
        "moments": [{
            "kind": "sunset",
            "label": "just_for_fun",
            "line": say("Sunset is at 4pm, behind a cloud. It did its best.", "The sunset will probably be hidden by cloud."),
            "window": window(sets - dt.timedelta(minutes=20), sets + dt.timedelta(minutes=20)),
        }],
        "radar_at": utc(NOW.replace(minute=5)),
        "oldest_at": utc(NOW.replace(hour=6, minute=0)),
        "calibrated": True,
        "missing": [],
        "sources": [FORECAST, RADAR],
    }


def receipts():
    rain = {"min_mm": 0.2, "period_h": 12}
    # What we said, and what happened. None is a gauge that did not answer.
    said = [(30, None), (20, False), (65, True), (80, True), (10, False), (15, True), (55, False), (90, True), (85, True),
            (35, None), (25, False), (5, False), (40, True), (70, True)]
    here = []
    for n, (percent, happened) in enumerate(said):
        day = MIDNIGHT - (n + 1) * DAY
        pending = n == 0
        here.append({
            "date": day.date().isoformat(),
            "window": window(day + 8 * HOUR, day + 20 * HOUR),
            # Without a gauge the radar is the judge, and it cannot see a drizzle.
            "event": {**rain, "min_mm": 0.5} if n == 4 else rain,
            "issued_at": utc(day - 6 * HOUR),
            "replayed": n >= 9,
            "said_pct": percent,
            "happened": happened,
            "pending": pending,
            "measured_by": None if happened is None else
            {"kind": "radar"} if n == 4 else {"kind": "gauge", "name": "Example gauge", "distance_km": 3.2},
        })
    bins = lambda rows: [{"said_pct": s, "happened": h, "of": o} for s, h, o in rows]
    return {
        "time_zone": ZONE,
        "mood": "witty",
        "score": say("Of the 8 days we can check, we called 6 the right way round. The other 2 are on this page.",
                     "6 of the 8 days we could check went the likelier way."),
        "undecided_calls": 0,
        "worst_miss": say("On Saturday we said 15%. It rained on people who believed us.",
                          "On Saturday 19 December we gave rain a 15% chance, and it rained."),
        "here": here,
        "region": [
            {"event": rain, "replayed": False, "days": 8, "skill_pct": None, "undecided": 0,
             "bins": bins([(12.5, 1, 2), (20.0, 0, 1), (60.0, 1, 2), (85.0, 3, 3)])},
            {"event": rain, "replayed": True, "days": 120, "skill_pct": 31.0, "undecided": 12,
             "bins": bins([(7.0, 2, 31), (24.0, 6, 27), (46.0, 9, 20), (68.0, 13, 19), (88.0, 21, 23)])},
        ],
        "sources": [FORECAST, GAUGE, RADAR],
    }


NEW_YEAR = dt.datetime(2027, 1, 1, tzinfo=dt.timezone.utc)
EASTER_MONDAY = dt.datetime(2027, 3, 29, tzinfo=dt.timezone.utc)


def moments():
    row = lambda *steps: list(steps)
    skies = [row("washout", "wet"), row("wet", "washout"), row("wet", "damp"), row("damp", "wet"), row("dry", "damp")]
    skies += [row("dry", "dry") for _ in range(13)]
    watching = {
        "id": "example-1",
        "cell": CELL,
        "time_zone": ZONE,
        "window": window(NEW_YEAR + 12 * HOUR, NEW_YEAR + 16 * HOUR),
        "kind": "stays_dry",
        "mood": "witty",
        "state": "watching",
        "dry_pct": 70,
        "versions": {
            "issued_at": utc(MIDNIGHT),
            "covers": window(NEW_YEAR + 6 * HOUR, NEW_YEAR + 18 * HOUR),
            "step_h": 6,
            "dry": 13,
            "of": 18,
            "skies": skies,
        },
        "answer_from": None,
        "looked_at": utc(NOW.replace(hour=7, minute=0)),
        "next_look_at": utc(NOW.replace(hour=13, minute=0)),
        "lines": [say("13 of 18 stay dry. The other 5 are writing a strongly worded letter.", "13 of 18 versions stay dry.")],
        "notices": [],
        "missing": [],
        "sources": [MODELS],
    }
    easter = window(EASTER_MONDAY + 8 * HOUR, EASTER_MONDAY + 16 * HOUR)  # 9am to 5pm in British Summer Time.
    distant = {
        **watching,
        "id": "example-2",
        "window": easter,
        "mood": "plain",
        "state": "too_far",
        "dry_pct": None,
        "versions": None,
        "answer_from": utc(EASTER_MONDAY - 15 * DAY),
        "looked_at": None,
        "next_look_at": utc(EASTER_MONDAY - 15 * DAY),
        "lines": [say("Nobody knows yet, whatever the newspapers say. Ask again from 14 March.",
                      "It is too far ahead. The first answer comes on 14 March.")],
    }
    return watching, distant


def suggestions():
    may = dt.datetime(2027, 5, 3, tzinfo=dt.timezone.utc)
    # 9am to 5pm on the clock.
    daytime = lambda name, day, nine: {"name": name, "window": window(day + nine * HOUR, day + (nine + 8) * HOUR)}
    return {
        "time_zone": ZONE,
        "suggestions": [
            daytime("New Year's Day", NEW_YEAR, 9),
            daytime("Easter Monday", EASTER_MONDAY, 8),
            daytime("Early May bank holiday", may, 8),
        ],
        "sources": [source("example-holidays", "Example bank holidays")],
    }


# An invented garden: metres east and north of the pin, with the size and height of whatever stands there.
THINGS = [
    (-16, -13, 15, 6, 8.0),    # The house, to the south and west.
    (-14, 14, 30, 7, 7.5),     # The neighbours at the back.
    (9, -20, 0.4, 34, 1.8),    # Fences.
    (-10, -7, 0.4, 21, 1.8),
    (11, -9, 5, 5, 5.5),       # A tree next door.
    (-8, 9, 3, 2, 2.2),        # The shed.
]


def height_at(east, north):
    return max((h for x, y, w, d, h in THINGS if x <= east < x + w and y <= north < y + d), default=0.0)


def skyline(east, north):
    """Hundredths of a degree, every half degree clockwise from north."""
    line = []
    for step in range(720):
        way = math.radians(step / 2)
        x, y = math.sin(way), math.cos(way)
        line.append(max(math.degrees(math.atan2(height_at(east + r * x, north + r * y), r)) for r in
                        (0.5 + 0.25 * k for k in range(140))))
    return line


POINTS = [(0.0, 0.0)] + [(e / 1.0, n / 1.0) for n in (2, 1, 0, -1, -2) for e in (-2, -1, 0, 1, 2) if (e, n) != (0, 0)]
SKYLINES = [skyline(*p) for p in POINTS]


def lit(when):
    """Which points the sun reaches under a clear sky."""
    altitude, azimuth = sun(when)
    return [altitude > 0 and altitude > line[int(azimuth * 2) % 720] for line in SKYLINES]


def shorts(numbers):
    return base64.b64encode(b"".join(struct.pack("<H", round(n)) for n in numbers)).decode()


SURVEY = {"id": "example-1m", "name": "Example garden scan", "flown": "2016 to 2022", "cell_m": 1.0}


def patch():
    open_sky = lambda line: 100 * sum(math.cos(math.radians(a)) ** 2 for a in line) / len(line)
    return {
        "version": 1,
        "made_at": utc(NOW.replace(minute=2)),
        "survey": SURVEY,
        "sources": [SCAN],
        "standing_on": "ground",
        "covered_by_m": None,
        "coverage_pct": 98.0,
        "points": [
            {"east_m": e, "north_m": n, "sky_pct": round(open_sky(line), 1), "skyline": shorts(100 * a for a in line)}
            for (e, n), line in zip(POINTS, SKYLINES)
        ],
    }


def png(width, height, greys):
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + bytes(greys[y * width:(y + 1) * width]) for y in range(height))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def preview():
    size = 80
    middle = size / 2
    slope = lambda col, row: 1.5 + 0.01 * col
    spots = [(c, r) for r in range(size) for c in range(size)]
    top = {(c, r): slope(c, r) + height_at(c + 0.5 - middle, middle - r - 0.5) for c, r in spots}
    shade = [int(max(30, min(250, 150 + 28 * (top[(c, r)] - top[(max(0, c - 1), max(0, r - 1))])))) for c, r in spots]
    metres = 111320.0
    across = metres * math.cos(math.radians(LAT))
    return {
        "survey": SURVEY,
        "sources": [SCAN],
        "width": size,
        "height": size,
        "cell_m": 1.0,
        "heights_cm": shorts(100 * top[s] for s in spots),
        "ground_cm": shorts(100 * slope(*s) for s in spots),
        "base_m": 44.0,
        "pin_col": middle,
        "pin_row": middle,
        "to_lat_lon": [LAT + middle / metres, 0.0, -1 / metres, LON - middle / across, 1 / across, 0.0],
        "grid_north_deg": 1.5,
        "relief_png": base64.b64encode(png(size, size, shade)).decode(),
    }


def stretches(flags):
    """Pairs of indexes, from the first that is set up to the first after it that is not."""
    edges = [i for i in range(len(flags) + 1) if (i < len(flags) and flags[i]) != (i > 0 and flags[i - 1])]
    return list(zip(edges[::2], edges[1::2]))


def garden_day():
    five = dt.timedelta(minutes=5)
    grid = [lit(MIDNIGHT + n * five) for n in range(288)]
    share = [round(100 * sum(row) / len(row)) for row in grid]
    best = max(range(len(POINTS)), key=lambda p: sum(row[p] for row in grid))
    longest = max(stretches([row[best] for row in grid]), key=lambda s: s[1] - s[0])
    sunny = lambda day: sum(sum(lit(day + n * 3 * five)) > 12 for n in range(96)) >= 2
    first = next(d for d in range(400) if sunny(MIDNIGHT + d * DAY))
    back = (MIDNIGHT + first * DAY).date()
    midnight_on = lambda n: utc(MIDNIGHT + n * five)
    return {
        "time_zone": ZONE,
        "mood": "witty",
        "from": utc(MIDNIGHT),
        "step_min": 5,
        "lit_pct": share,
        "windows": [{"from": midnight_on(a), "to": midnight_on(b)} for a, b in stretches([s > 50 for s in share])],
        "hours": [{
            "at": utc(MIDNIGHT + h * HOUR),
            "lit_min": 5 * sum(s > 50 for s in share[12 * h:12 * h + 12]),
            "clear_pct": round(max(0, 100 - at(CLOUD, h))),
        } for h in range(24)],
        "best_seat": {
            "east_m": POINTS[best][0],
            "north_m": POINTS[best][1],
            "lit_min": 5 * sum(row[best] for row in grid),
            "window": {"from": midnight_on(longest[0]), "to": midnight_on(longest[1])},
        },
        "season": {"kind": "all_year"} if first == 0 else
        {"kind": "returns", "earliest": (back - 2 * DAY).isoformat(), "latest": (back + 2 * DAY).isoformat()},
        "lines": [say("Three hours of sun, and lunch is at one. Eat early.", "The patch is in sun from 9:20am to 12:20pm if the sky is clear."),
                  say("Move the chair to the fence for another 50 minutes.", "The south-east corner keeps the sun until 1:10pm.")],
        "oldest_at": utc(NOW.replace(hour=6, minute=0)),
        "calibrated": True,
        "missing": [],
        "sources": [SCAN, FORECAST],
    }


def places():
    return {
        "places": [
            {"name": "Royal Observatory, Greenwich", "kind": "landmark", "cell": CELL, "centre": None},
            {"name": "Greenwich, London", "kind": "settlement", "cell": CELL, "centre": None},
            {"name": "SE10 8XJ", "kind": "postcode", "cell": CELL, "centre": {"lat": LAT, "lon": LON}},
        ],
        "sources": [source("example-names", "Example place names")],
    }


def regions():
    return {"regions": [{
        "id": "gb",
        "name": "United Kingdom",
        "time_zone": ZONE,
        "default_locale": "en-GB",
        "bounds": {"south": 49.8, "west": -8.7, "north": 60.9, "east": 1.8},
        "warnings_url": "https://weather.metoffice.gov.uk/warnings-and-advice/uk-warnings",
        "patches": False,
    }]}


def write(name, reply):
    """One line for each field, and for each item of a long list, so that a change is easy to read."""
    line = lambda value: json.dumps(value, ensure_ascii=False)
    fields = []
    for key, value in reply.items():
        long = isinstance(value, list) and value and isinstance(value[0], dict)
        fields.append(f"{line(key)}: " + ("[\n  " + ",\n  ".join(map(line, value)) + "\n ]" if long else line(value)))
    (OUT / f"{name}.json").write_text("{\n " + ",\n ".join(fields) + "\n}\n", encoding="utf-8")


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    watching, distant = moments()
    write("forecast", forecast())
    write("outlook", outlook())
    write("answers", answers(patch=False))
    write("answers-patch", answers(patch=True))
    write("sky", sky())
    write("receipts", receipts())
    write("moments", {"moments": [watching, distant]})
    write("moment", watching)
    write("suggestions", suggestions())
    write("patch", {"status": "ready", "patch": patch()})
    write("preview", {"status": "ready", "preview": preview()})
    write("garden-day", garden_day())
    write("places", places())
    write("regions", regions())
    write("install", {"token": "made-up"})
