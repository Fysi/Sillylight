/**
 * A pin, a postcode and a token go through the running Workers in every way we could think of. Afterwards nothing that
 * was logged, kept or sent on may show them.
 */
import { setTimeout as sleep } from "node:timers/promises";
import { afterAll, beforeAll, expect, test } from "vitest";
import { seen } from "./internet";
import { api, eventually, jobs, logged, rows, run, server, start } from "./harness";

beforeAll(start);
afterAll(() => server.close());

const PIN = { lat: 42.512345, lon: -35.512345 };
const POSTCODE = "ZZ9 9ZZ";

let callers = 0;
async function send(method: string, path: string, body?: unknown, headers: Record<string, string> = {}) {
  const text = typeof body === "string" ? body : JSON.stringify(body);
  const type = body === undefined ? {} : { "content-type": "application/json" };
  const address = { "cf-connecting-ip": `192.0.2.${++callers}` };
  const response = await api().fetch(path, { method, body: text, headers: { ...address, ...type, ...headers } });
  return { status: response.status, text: await response.text() };
}

/** Everything in the database, the cache and the file store, with its keys and labels. */
async function kept(): Promise<string> {
  const { CACHE, FILES } = await api().getEnv();
  const all: unknown[] = [];
  const tables = await rows<{ name: string }>("SELECT name FROM sqlite_master WHERE type = 'table'");
  for (const { name } of tables.filter((table) => !table.name.startsWith("_cf"))) {
    all.push(name, await rows(`SELECT * FROM "${name}"`));
  }
  for (const { name, metadata } of (await CACHE.list()).keys) all.push(name, metadata, await CACHE.get(name));
  for (const { key } of (await FILES.list()).objects) all.push(key, await (await FILES.get(key))!.text());
  return JSON.stringify(all);
}

/** Close enough to find the house, so the third decimal is already too much. */
const FORBIDDEN = [/42\.51[0-9]/, /35\.51[0-9]/, /4251[0-9]{2}/, /zz9\W{0,3}9zz/i, /ZZ9%20/i, /zz9\+/i];

test("pins, postcodes and tokens leave no trace", async () => {
  logged();
  // The ordinary ways.
  const { token } = JSON.parse((await send("POST", "/v1/installs")).text);
  const bearer = { authorization: `Bearer ${token}` };
  expect(JSON.parse((await send("POST", "/v1/patches/preview", { pin: PIN })).text).status).toBe("ready");
  const made = await send("POST", "/v1/patches", { pin: PIN, standing_on: "ground" });
  expect(made.status).toBe(200);
  const cell = { lat: 42.5, lon: -35.5 };
  const { patch } = JSON.parse(made.text);
  expect((await send("POST", "/v1/patches/sun", { cell, patch })).status).toBeLessThan(500);
  const found = await send("POST", "/v1/places/search", { region: "xx", text: POSTCODE });
  expect(JSON.parse(found.text).places).toHaveLength(1);
  const hour = Math.ceil(Date.now() / 3_600_000) * 3_600 + 86_400;
  const utc = (seconds: number) => new Date(seconds * 1000).toISOString().replace(".000", "");
  const window = { from: utc(hour), to: utc(hour + 7_200) };
  const moment = await send("POST", "/v1/moments", { cell, window, kind: "stays_dry" }, bearer);
  expect(moment.status).toBe(201);

  // The mistakes that an app or a person makes.
  const refused = [
    await send("GET", `/v1/forecast?lat=${PIN.lat}&lon=${PIN.lon}`),
    await send("GET", `/v1/places/${encodeURIComponent(POSTCODE)}`),
    await send("GET", `/v1/places/search?text=${encodeURIComponent(POSTCODE)}&region=xx`),
    await send("GET", `/v1/moments?token=${token}`),
    await send("GET", `/v1/moments/${token}`, undefined, bearer),
    await send("GET", "/v1/moments", undefined, { authorization: `Bearer ${token}x` }),
    await send("POST", "/v1/moments", { cell: PIN, window, kind: "stays_dry" }, bearer),
    await send("POST", "/v1/patches", { pin: { lat: String(PIN.lat), lon: PIN.lon }, [POSTCODE]: 1 }),
    await send("POST", "/v1/patches", `{"pin":{"lat":${PIN.lat},"lon":${PIN.lon}`),
    await send("POST", "/v1/places/search", { region: POSTCODE, text: POSTCODE }),
  ];
  for (const { status, text } of refused) {
    expect(status, text).toBeGreaterThanOrEqual(400);
    expect(status, text).toBeLessThan(500);
    for (const secret of [...FORBIDDEN, token]) expect(text).not.toMatch(secret);
  }
  // A crash while a pin is in memory, and the background work.
  const crash = JSON.stringify([{ op: "panic", message: `${PIN.lat},${PIN.lon} ${POSTCODE} ${token}` }]);
  expect((await send("POST", "/probe", crash)).status).toBe(500);
  await jobs().scheduled({ cron: "*/5 * * * *" });
  // To somebody no test has a stub for, as a call that nobody thought of would be.
  await run("http", { url: "https://nobody.example/", timeout_ms: 1_000, max_bytes: 1_000 }).catch(() => {});

  const lines: string[] = [];
  await eventually(() => {
    lines.push(...logged());
    expect(lines.join("\n")).toContain('"tidy"');
  });
  await sleep(300);
  const logs = [...lines, ...logged()].join("\n");
  const store = await kept();
  const sent = JSON.stringify(seen);

  // The search finds what is allowed to be there, so it would find the rest.
  expect(logs).toContain("/v1/patches/preview");
  expect(store).toContain(JSON.parse(moment.text).id);
  expect(store).toContain("42.50,-35.50");
  expect(sent).toContain("https://nobody.example/");
  for (const [where, text] of Object.entries({ logs, store, sent })) {
    for (const secret of [...FORBIDDEN, new RegExp(token), new RegExp(token.slice(0, 16))]) {
      expect(text, where).not.toMatch(secret);
    }
    expect(text, where).not.toMatch(/192\.0\.2\./);
  }
});
