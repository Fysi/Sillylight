/**
 * What one request may cost, so that a change that makes a route dearer is seen before it is deployed.
 *
 * This is the build that ships, with everything stored that a route reads. See `counting.js` and `greenwich.ts`.
 */
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { afterAll, beforeAll, expect, test } from "vitest";
import { createTestHarness } from "wrangler";
import { CLOCK, DAY, HOUR, NOW, outside, store } from "./greenwich";
import { type Env, type QueueEntry, changed, here } from "./harness";
import { seen } from "./internet";

type Most = { r2: number; d1: number; kv: number; out: number; queue?: number; bytes: number };

/**
 * The most that one request may use when everything it needs is stored: calls to R2, D1 statements, calls to KV,
 * requests to other services, and bytes in the body before Cloudflare compresses it. The calls are what was measured
 * on 25 December 2026, so one more fails. None of these puts a job in the queue. The size leaves room for new words,
 * and the measured one stands beside it.
 *
 * If a test here fails, first ask whether the route needs what it now uses. If so, change the number.
 */
const MOST: Record<string, Most> = {
  "GET forecast": { r2: 21, d1: 3, kv: 0, out: 0, bytes: 90_000 }, // 75,203
  "GET answers": { r2: 19, d1: 1, kv: 3, out: 0, bytes: 4_000 }, // 2,524
  "POST answers": { r2: 19, d1: 1, kv: 3, out: 0, bytes: 4_000 }, // 2,926
  "GET sky": { r2: 22, d1: 2, kv: 0, out: 0, bytes: 2_500 }, // 1,334
  "GET outlook": { r2: 19, d1: 1, kv: 3, out: 0, bytes: 12_000 }, // 9,719
  "GET receipts": { r2: 21, d1: 3, kv: 0, out: 0, bytes: 8_000 }, // 6,003
  "POST places/search": { r2: 0, d1: 0, kv: 0, out: 0, bytes: 2_000 }, // 1,170
  // Three moments at one place.
  "GET moments": { r2: 19, d1: 3, kv: 0, out: 0, bytes: 10_000 }, // 8,390
  "POST patches/preview": { r2: 18, d1: 6, kv: 0, out: 0, bytes: 70_000 }, // 58,225
  // It asks for the hills around, and the Observatory is on the edge of two files.
  "POST patches": { r2: 15, d1: 6, kv: 0, out: 2, bytes: 45_000 }, // 36,316
  "GET healthz": { r2: 0, d1: 7, kv: 0, out: 0, bytes: 1_000 }, // 755
};

const cell = { lat: 51.48, lon: 0 };
/** The Observatory. */
const pin = { lat: 51.477811, lon: -0.001475 };
let token: string;
let patch: unknown;

const BODIES: Record<string, () => unknown> = {
  "POST answers": () => ({ cell, patch }),
  "POST places/search": () => ({ region: "gb", text: "green" }),
  "POST patches/preview": () => ({ pin }),
  "POST patches": () => ({ pin }),
};

/** An answer with a part missing is cheaper than it should be, so none is measured until it is complete. */
const IS_COMPLETE: Record<string, (answer: any) => boolean> = {
  "GET forecast": (it) => it.calibrated && it.hours.length === 120 && it.missing.length === 0,
  "GET answers": (it) => it.calibrated && it.answers.length === 3,
  "POST answers": (it) => it.answers.length === 3 && it.sources.some(({ id }: any) => id === "gb-eng-composite-2022"),
  "GET sky": (it) => it.radar_at !== null && it.missing.length === 0,
  "GET outlook": (it) => it.includes_weathernext && it.parts.length > 50 && it.missing.length === 0,
  "GET receipts": (it) => it.here.length === 14 && it.region.length === 1,
  "POST places/search": (it) => it.places.length === 10,
  "GET moments": (it) => it.moments.length === 3 && it.moments.every((moment: any) => moment.versions),
  "POST patches/preview": (it) => it.status === "ready",
  "POST patches": (it) => it.status === "ready",
  "GET healthz": (it) => it.status === "ok",
};

const server = createTestHarness({
  root: here,
  workers: [
    {
      configPath: changed("wrangler.api.jsonc", "counting", (raw) => {
        const staging = raw.env!.staging!;
        raw.main = "../tests/counting.js";
        staging.d1_databases![0]!.migrations_dir = "../migrations";
        staging.vars = { ...staging.vars, CLOCK };
      }),
      env: "staging",
    },
  ],
});
const api = () => server.getWorker<Env>("sillylight-weather-api-staging");

let callers = 0;
/** Sends a request, each from another address because of the rate limits. */
async function ask(route: string, body = BODIES[route]?.()) {
  const [method, path] = route.split(" ");
  const url = path === "healthz" ? "/healthz" : `/v1/${path}${method === "GET" && path !== "moments" ? "?lat=51.48&lon=0.00" : ""}`;
  const headers: Record<string, string> = { "cf-connecting-ip": `192.0.2.${callers++ % 256}` };
  if (body) headers["content-type"] = "application/json";
  if (path === "moments") headers.authorization = `Bearer ${token}`;
  const before = seen.length;
  const response = await api().fetch(url, { method, headers, body: body ? JSON.stringify(body) : null, cf: { country: "GB" } });
  const text = await response.text();
  if (!response.ok) throw new Error(`${route}: ${response.status} ${text}`);
  const calls = response.headers.get("x-calls")!.split(",");
  const count = (start: string) => calls.filter((call) => call.startsWith(start)).length;
  const used: Most = {
    r2: count("FILES."),
    d1: count("DB.prepare"),
    kv: count("CACHE."),
    out: seen.length - before,
    queue: count("JOBS."),
    bytes: Buffer.byteLength(text),
  };
  return { answer: JSON.parse(text), used };
}

beforeAll(async () => {
  await server.listen();
  await api().applyD1Migrations("DB");
  await store(await api().getEnv());
  const worker = (await api().getExport()) as unknown as QueueEntry;
  const messages = outside().map((job, n) => {
    return { id: `m${n}`, timestamp: new Date(), attempts: 1, body: JSON.stringify({ kind: "region", region: "gb", job }) };
  });
  for (const message of messages) await worker.queue("sillylight-weather-jobs-staging", [message]);
  ({ token } = (await ask("POST installs")).answer);
  await ask("GET outlook");
  for (const days of [10, 11, 12]) {
    const from = NOW - (NOW % DAY) + days * DAY + 12 * HOUR;
    const [start, end] = [from, from + 3 * HOUR].map((time) => new Date(time * 1000).toISOString().replace(".000", ""));
    await ask("POST moments", { cell, window: { from: start, to: end }, kind: "stays_dry" });
  }
  ({ patch } = (await ask("POST patches")).answer);
});
afterAll(() => server.close());

test.each(Object.entries(MOST))("%s stays cheap", async (route, most) => {
  await ask(route); // Whatever can be kept for the next request is kept now.
  const { answer, used } = await ask(route);
  expect(IS_COMPLETE[route]!(answer), "a complete answer").toBe(true);
  const dearer = Object.entries(used).filter(([what, n]) => n > (most[what as keyof Most] ?? 0));
  expect(Object.fromEntries(dearer), `more than the most, which is ${JSON.stringify(most)}`).toEqual({});
});

/** Processor time that workerd has used so far, in the kernel's steps of 10 ms. */
function processorTime(): number {
  const pids = execFileSync("pgrep", ["-P", String(process.pid), "workerd"], { encoding: "utf8" }).trim().split("\n");
  const fields = pids.map((pid) => readFileSync(`/proc/${pid}/stat`, "utf8").split(") ")[1]!.split(" "));
  return fields.reduce((sum, field) => sum + Number(field[11]) + Number(field[12]), 0);
}

/**
 * Most of what workerd does here is to play R2 and D1. So the same calls are made once more without our code, and that
 * is the yardstick. It makes the limit fit slow and busy machines as well.
 */
test.runIf(process.platform === "linux")("a forecast takes little work", async () => {
  const spent = async (request: () => Promise<unknown>) => {
    for (let i = 0; i < 10; i++) await request();
    const before = processorTime();
    for (let i = 0; i < 30; i++) await request();
    return processorTime() - before;
  };
  const all = await spent(() => ask("GET forecast"));
  const storage = await spent(async () => expect((await api().fetch("/again")).status).toBe(200));
  // 20 runs on a busy machine gave 0.63 to 0.84, which was 11 to 14 ms. The limit is four times the middle of that.
  expect((all - storage) / storage, "our own work, compared with that of storage").toBeLessThan(3);
});
