import { afterAll, beforeAll, expect, test } from "vitest";
import { strayCalls } from "./internet";
import { api, logged, records, rows, run, server, start } from "./harness";

beforeAll(start);
afterAll(() => server.close());

/** Testville, which has a forecast and a laser scan but is nowhere. */
const HERE = "lat=42.5&lon=-35.5";
const CELL = { lat: 42.5, lon: -35.5 };

let callers = 0;
/** A caller nobody has seen, as Cloudflare would name them, so that no test uses up another's limits. */
const newcomer = () => ({ "cf-connecting-ip": `192.0.2.${++callers}` });

async function call(method: string, path: string, init: { json?: unknown; headers?: Record<string, string>; cf?: object } = {}) {
  const headers: Record<string, string> = { ...newcomer(), ...init.headers };
  if (init.json) headers["content-type"] = "application/json";
  const body = init.json ? JSON.stringify(init.json) : undefined;
  const response = await api().fetch(path, { method, headers, body, cf: init.cf });
  const text = await response.text();
  return { status: response.status, headers: response.headers, json: text ? JSON.parse(text) : undefined };
}

test("a forecast goes all the way through, with one line in the log", async () => {
  logged();
  const reply = await call("GET", `/v1/forecast?${HERE}`);
  expect(reply.status).toBe(200);
  expect(reply.json.hours).toHaveLength(48);
  expect(reply.headers.get("cache-control")).toBe("private, max-age=60");
  const [line, ...more] = records();
  expect(more).toEqual([]);
  expect(line).toEqual({
    event: "request",
    request_id: reply.headers.get("x-request-id"),
    method: "GET",
    route: "/v1/forecast",
    status: 200,
    duration_ms: expect.any(Number),
    error: "",
  });
  expect(strayCalls()).toEqual([]);
});

test("the UK is served, and a raw model stands in while it has no files", async () => {
  const regions = (await call("GET", "/v1/regions")).json.regions.map((region: { id: string }) => region.id);
  expect(regions).toContain("gb");
  // The Royal Observatory in Greenwich, rounded.
  const reply = await call("GET", "/v1/forecast?lat=51.48&lon=0&locale=en-x-test");
  expect([reply.status, reply.json.calibrated]).toEqual([200, false]);
});

test("requests that come at once cannot pass the limit on moments", async () => {
  const { json: install } = await call("POST", "/v1/installs");
  const headers = { authorization: `Bearer ${install.token}` };
  const utc = (hours: number) => new Date((Math.ceil(Date.now() / 3_600_000) + hours) * 3_600_000).toISOString().replace(".000", "");
  // A phone that gives up waiting asks again while its first request is still running.
  const ask = (n: number) => call("POST", "/v1/moments", { json: { cell: CELL, window: { from: utc(24 + n), to: utc(25 + n) }, kind: "stays_dry" }, headers });
  const replies = await Promise.all(Array.from({ length: 60 }, (_, n) => ask(n >> 1)));
  expect(replies.filter(({ status }) => status === 201)).toHaveLength(20);
  const { moments } = (await call("GET", "/v1/moments", { headers })).json;
  expect(new Set(moments.map(({ window }: any) => window.from)).size).toBe(20);
  expect(moments).toHaveLength(20);
  expect((await call("DELETE", "/v1/installs/me", { headers })).status).toBe(204);
});

test("a phone gets a token, watches a moment and leaves nothing behind", async () => {
  const { json: install, status } = await call("POST", "/v1/installs");
  expect(status).toBe(201);
  expect(install.token).toMatch(/^[0-9a-f]{64}$/);
  const headers = { authorization: `Bearer ${install.token}` };
  const from = new Date(Math.ceil(Date.now() / 3_600_000) * 3_600_000 + 86_400_000);
  const window = { from: from.toISOString().replace(".000", ""), to: new Date(+from + 3 * 3_600_000).toISOString().replace(".000", "") };
  const made = await call("POST", "/v1/moments", { json: { cell: CELL, window, kind: "stays_dry" }, headers });
  expect(made.status, JSON.stringify(made.json)).toBe(201);
  expect((await call("GET", "/v1/moments", { headers })).json.moments).toHaveLength(1);
  expect((await call("GET", `/v1/moments/${made.json.id}`)).status).toBe(401);
  expect(JSON.stringify(await rows("SELECT * FROM installs"))).not.toContain(install.token);

  expect((await call("DELETE", "/v1/installs/me", { headers })).status).toBe(204);
  expect(await rows("SELECT id FROM installs UNION ALL SELECT id FROM moments")).toEqual([]);
  expect((await call("GET", "/v1/moments", { headers })).status).toBe(401);
});

test("only Cloudflare says which country a caller is in", async () => {
  // The made-up outlook has WeatherNext 3 in it for any known country but the US, like the licence.
  const shown = async (country: string | undefined, headers = {}) => {
    const reply = await call("GET", `/v1/outlook?${HERE}`, { cf: country ? { country } : {}, headers });
    expect(reply.status).toBe(200);
    return reply.json.includes_weathernext;
  };
  expect(await shown("GB")).toBe(true);
  expect(await shown("US")).toBe(false);
  expect(await shown("US", { "cf-ipcountry": "GB" })).toBe(false);
  expect(await shown("GB", { "cf-ipcountry": "US" })).toBe(true);
  expect(await shown(undefined, { "cf-ipcountry": "GB" })).toBe(false);
  expect(await shown("T1", { "CF-IPCountry": "GB, GB" })).toBe(false);
});

test("a caller is slowed down, and cannot get a fresh limit by naming another address", async () => {
  const me = newcomer();
  const install = (headers = {}) => call("POST", "/v1/installs", { headers: { ...me, ...headers } });
  const statuses: number[] = [];
  // Twice the limit, because the clock minute may turn halfway.
  for (let n = 0; n < 21; n++) statuses.push((await install()).status);
  expect(statuses.slice(0, 10)).toEqual(Array(10).fill(201));
  expect(statuses).toContain(429);
  const forged = { "x-forwarded-for": "198.51.100.7", "x-real-ip": "198.51.100.7", "true-client-ip": "198.51.100.7", forwarded: "for=198.51.100.7" };
  const refused = await install(forged);
  expect([refused.status, refused.json.code]).toEqual([429, "rate_limited"]);
  expect(refused.headers.get("retry-after"), "the period in wrangler.api.jsonc").toBe("60");
  expect((await call("GET", `/v1/forecast?${HERE}`, { headers: me })).status, "counted apart").toBe(200);
});

test("odd requests get a problem and never the platform's plain-text page", async () => {
  // The last is short enough for workerd and too long for Rust's `http::Uri`.
  const long = `/${"a".repeat(65_525)}`;
  for (const path of ["/nope", "/v1/moments/%ff", "/v1/|{}^`[]?q=|{}^`[]", long]) {
    const response = await api().fetch(path, { headers: newcomer() });
    expect(response.headers.get("content-type"), path.slice(0, 40)).toBe("application/problem+json");
    expect(response.status, path.slice(0, 40)).toBeLessThan(500);
  }
  expect(records()).toContainEqual({ event: "fault", what: "request", error: "invalid input: unreadable URL or headers" });
});

test("a panic says where and not what, and the next request works", async () => {
  await call("GET", "/healthz");
  logged();
  const secret = "SE10 9NF at 51.4779123";
  const crash = await api().fetch("/probe", { method: "POST", body: JSON.stringify([{ op: "panic", message: secret }]) });
  expect(crash.status).toBe(500);
  for (let n = 0; n < 5; n++) expect((await call("GET", `/v1/forecast?${HERE}`)).status).toBe(200);
  expect((await run("ids")).secret).toMatch(/^[0-9a-f]{64}$/);

  const lines = logged();
  expect(lines.join("\n")).toMatch(/\{"at":"[^"]*made_up\.rs:\d+","event":"panic"\}/);
  expect(lines.join("\n")).not.toContain("SE10");
  expect(lines.join("\n")).not.toContain("51.4779");
});

test("everybody is served again after a panic in the middle of other requests", async () => {
  const forecast = () => api().fetch(`/v1/forecast?${HERE}`, { headers: newcomer() });
  const panic = () => api().fetch("/probe", { method: "POST", body: '[{"op":"panic","message":"x"}]' });
  // Those that were running at that moment may fail with it.
  await Promise.all([forecast(), forecast(), panic(), forecast(), forecast()]);
  for (let n = 0; n < 6; n++) expect((await forecast()).status).toBe(200);
});
