/**
 * What the UK build needs to answer for the Royal Observatory in Greenwich, at 12:20 UTC on 25 December 2026.
 *
 * The forecast, the radar frame and the outlooks are the recordings in this repo, and the Worker's own jobs load them.
 * WeatherNext 3, the receipts, the frost season and the laser scan are invented.
 */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Env } from "./harness";
import { stub } from "./internet";

export const CLOCK = "2026-12-25T12:20:00Z";
export const HOUR = 3600;
export const DAY = 24 * HOUR;
export const NOW = Date.parse(CLOCK) / 1000;

/** The forecast site at the Observatory. */
const SITE = "00352533";
const PLACE = { lat: 51.48, lon: 0 };
const MODELS = "providers/tests/fixtures/";
const MET_OFFICE = "metoffice/fixtures/";

const read = (path: string) => readFileSync(join(import.meta.dirname, "../../crates", path));
const readJson = (path: string) => JSON.parse(read(path).toString());

/** Puts the outside world in place, and says which jobs load it. */
export function outside(): unknown[] {
  openMeteo();
  // Sea all around, which is how the publisher of the hills says that it has no file.
  const sea = "<Error><Code>NoSuchKey</Code></Error>";
  stub("https://copernicus-dem-30m.s3.eu-central-1.amazonaws.com", () => new Response(sea, { status: 404 }));
  // One recorded frame, with the time in it changed from 09:45 to the newest one that is out.
  const frame = Buffer.from(read(`${MET_OFFICE}http/013.bin`).toString("latin1").replaceAll("094500", "121500"), "latin1");
  stub("https://met-office-radar-obs-data.s3.eu-west-2.amazonaws.com", () => new Response(frame));
  return [{ truth: "frame" }, ...spot()];
}

/** Five days of every parameter, all from one recorded file of each with its time changed. */
function spot(): unknown[] {
  const unused = ["weather_symbols.nc", "cloud_base.nc"];
  type Listed = { file: string; param: string; expected: { sites: number; valid: number; blend: number } };
  const listed = (readJson(`${MET_OFFICE}spot/index.json`) as Listed[])
    .filter(({ file, expected }) => expected.sites === 28 && !unused.includes(file));
  const templates = new Map(listed.map(({ file, param, expected }) => {
    const bytes = read(`${MET_OFFICE}spot/${file}`);
    const time = Buffer.alloc(8);
    time.writeBigInt64LE(BigInt(expected.valid));
    return [param, { bytes, times: [bytes.indexOf(time), bytes.lastIndexOf(time)] }];
  }));
  const download = ({ url }: Request) => {
    const [, y, mo, d, h, param] = /\/(\d{4})(\d\d)(\d\d)T(\d\d)00Z-B\w+-(.+)\.nc$/.exec(url)!;
    const { bytes, times } = templates.get(param!)!;
    const copy = Buffer.from(bytes);
    for (const at of times) copy.writeBigInt64LE(BigInt(Date.UTC(+y!, +mo! - 1, +d!, +h!) / 1000), at);
    return new Response(copy);
  };
  for (const product of ["percentiles", "probabilities"]) {
    stub(`https://met-office-uk-spot-${product}.s3.eu-west-2.amazonaws.com`, download);
  }
  return listed.map(({ param, expected }) => {
    // A value for some hours is first there when those hours are over.
    const covers = Number(/-PT(\d+)H$/.exec(param)?.[1] ?? 0);
    const first = NOW - (NOW % HOUR) + covers * HOUR;
    const files = Array.from({ length: 121 - Math.max(covers, 1) }, (_, n) => [first + n * HOUR, expected.blend]);
    return { spot: { load: { param, reach: "all", files } } };
  });
}

function openMeteo() {
  const site = "https://ensemble-api.open-meteo.com";
  stub(site, ({ url }) => {
    const { pathname, searchParams } = new URL(url);
    const model = /^\/data\/(\w+)\/static\/meta\.json$/.exec(pathname)?.[1];
    if (model) return new Response(read(`${MODELS}run_${model}.json`));
    const models = searchParams.get("models")!;
    if (models === "google_weathernext3_ensemble_mean") return Response.json(weatherNext());
    const file = models.startsWith("ecmwf_ifs025_ensemble_mean,") ? "means"
      : models.startsWith("ecmwf_ifs025_ensemble,") ? "rain"
      : models === "ukmo_uk_ensemble_mean_2km" ? "uk_detail" : "uk_rain";
    return new Response(read(`${MODELS}${file}.json`));
  });
}

/** The shape of a real answer, with one invented number in each column. */
function weatherNext() {
  const columns: [string, string, number][] = [
    ["temperature_2m_p10", "°C", 13.57], ["temperature_2m_p90", "°C", 17.93],
    ["wind_speed_10m", "m/s", 21.37], ["cloud_cover", "%", 98.76],
    ["precipitation_p10", "mm", 7.531], ["precipitation_p25", "mm", 7.642], ["precipitation_p50", "mm", 7.753],
    ["precipitation_p75", "mm", 7.864], ["precipitation_p90", "mm", 7.975],
  ];
  const midnight = NOW - (NOW % DAY);
  return {
    latitude: 51.5, longitude: 0, generationtime_ms: 0.1, utc_offset_seconds: 0, timezone: "GMT",
    timezone_abbreviation: "GMT", elevation: 4,
    hourly_units: { time: "unixtime", ...Object.fromEntries(columns.map(([name, unit]) => [name, unit])) },
    hourly: {
      time: Array.from({ length: 360 }, (_, n) => midnight + n * HOUR),
      ...Object.fromEntries(columns.map(([name, , value]) => [name, Array(360).fill(value)])),
    },
  };
}

/** Stores what our own jobs would have made of weeks of measurements, and of the laser scan. */
export async function store({ DB, FILES }: Env) {
  const row = DB.prepare("INSERT INTO states (key, value, updated_at) VALUES (?1, ?2, ?3)");
  const rows: D1PreparedStatement[] = [];
  const past = Array.from({ length: 90 }, (_, n) => {
    const midnight = NOW - (NOW % DAY) - (n + 1) * DAY;
    return { date: new Date(midnight * 1000).toISOString().slice(0, 10), midnight };
  });

  for (const { date } of past) {
    const buckets = Array.from({ length: 10 }, (_, n) => ({ said: 30, happened: 3 * n, sum: 3 * n + 1.5 }));
    const tally = { date, replayed: false, event: rain(20), buckets, squared_error: 40, undecided: 2 };
    rows.push(row.bind(`gb.truth.day.${date}`, JSON.stringify(tally), NOW - HOUR));
  }
  const mark = { said: 0.37, happened: false, witness: { gauge: { name: "Invented Green", place: PLACE } } };
  const sites = Object.fromEntries(Array.from({ length: 90 }, (_, n) => [String(Number(SITE) + n * 100).padStart(8, "0"), mark]));
  const days = Object.fromEntries(past.slice(0, 14).map(({ date, midnight }) => {
    const window = { from: midnight + 8 * HOUR, to: midnight + 20 * HOUR };
    return [date, { window, issued_at: midnight - 4 * HOUR, event: rain(20), radar_event: rain(50), replayed: false, sites }];
  }));
  await FILES.put(`gb/truth/receipts/${SITE.slice(6)}`, JSON.stringify(days));

  const stations = Object.fromEntries(
    Array.from({ length: 150 }, (_, n) => [`invented-${n}`, { place: PLACE, height_m: 40, froze: true, nights: 170 }]),
  );
  await FILES.put("gb/truth/frost/2026-07-01", JSON.stringify({ until: NOW - (NOW % DAY), stations }));

  const lawn = () => 30;
  const roofsAndTrees = (e: number, n: number) => 30 + Math.max(0, 12 * Math.sin(e / 9) * Math.cos(n / 7));
  for (const [model, height] of [["surface", roofsAndTrees], ["ground", lawn]] as const) {
    const key = `gb/lidar/england-2022/TQ3575/${model}`;
    const tif = scan(height);
    await FILES.put(`${key}.tif`, tif);
    rows.push(row.bind(key, JSON.stringify({ stored: { bytes: tif.length } }), NOW - DAY));
  }
  // The newest hour of the weather stations, read at 12:02.
  rows.push(row.bind("gb.truth.stations", "", NOW - (NOW % HOUR) - HOUR));
  await DB.batch(rows);
}

const rain = (min_mm_e2: number) => ({ min_mm_e2, period_h: 12 });

/**
 * The 5 km square TQ3575 in cells of 1 m, as a GeoTIFF in tiles of 128 cells like the real one. Only the tiles near the
 * Observatory are worked out. All others are one and the same.
 */
function scan(height: (east: number, north: number) => number): Buffer {
  const [west, north, size, tile] = [535_000, 180_000, 5000, 128];
  const [e, n] = [538_888, 177_320];
  const across = Math.ceil(size / tile);
  const tiles: Buffer[] = [];
  const offsets: number[] = [];
  const draw = (left: number, top: number) => {
    const heights = Float32Array.from({ length: tile * tile }, (_, i) => height(left + (i % tile), top - Math.floor(i / tile)));
    return tiles.push(Buffer.from(heights.buffer)) - 1;
  };
  const far = draw(west, north);
  for (let i = 0; i < across * across; i++) {
    const [left, top] = [west + (i % across) * tile, north - Math.floor(i / across) * tile];
    const near = Math.abs(left + tile / 2 - e) < 700 && Math.abs(top - tile / 2 - n) < 700;
    offsets.push(8 + (near ? draw(left, top) : far) * tile * tile * 4);
  }
  const heights = Buffer.concat(tiles);
  const offsetsAt = 8 + heights.length;
  const lengthsAt = offsetsAt + 4 * offsets.length;
  const placeAt = lengthsAt + 4 * offsets.length;
  const tags = [
    [256, 4, 1, size], [257, 4, 1, size], [258, 3, 1, 32], [259, 3, 1, 1], [277, 3, 1, 1], [317, 3, 1, 1],
    [322, 3, 1, tile], [323, 3, 1, tile], [324, 4, offsets.length, offsetsAt], [325, 4, offsets.length, lengthsAt],
    [339, 3, 1, 3], [33550, 12, 3, placeAt], [33922, 12, 6, placeAt + 24],
  ] as const;
  const indexAt = placeAt + 9 * 8;
  const index = Buffer.alloc(2 + 12 * tags.length + 4);
  index.writeUInt16LE(tags.length);
  tags.forEach(([id, kind, count, value], i) => {
    index.writeUInt16LE(id, 2 + 12 * i);
    index.writeUInt16LE(kind, 4 + 12 * i);
    index.writeUInt32LE(count, 6 + 12 * i);
    index.writeUInt32LE(value, 10 + 12 * i);
  });
  const head = Buffer.from("II*\0\0\0\0\0", "latin1");
  head.writeUInt32LE(indexAt, 4);
  return Buffer.concat([
    head, heights,
    Buffer.from(Uint32Array.from(offsets).buffer),
    Buffer.from(Uint32Array.from(offsets, () => tile * tile * 4).buffer),
    Buffer.from(Float64Array.of(1, 1, 0, 0, 0, 0, west, north, 0).buffer),
    index,
  ]);
}
