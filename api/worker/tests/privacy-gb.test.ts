/** The UK's own way of handling a pin and a postcode, inside the running Worker: who is told, and what is left behind. */
import { setTimeout as sleep } from "node:timers/promises";
import { afterAll, beforeAll, expect, test } from "vitest";
import { seen, stub } from "./internet";
import { api, eventually, jobs, logged, rows, server, start } from "./harness";

beforeAll(start);
afterAll(() => server.close());

/** The Royal Observatory in Greenwich, whose scan we have to copy first, and Edinburgh Castle, read straight away. */
const PINS = [
  { lat: 51.477811, lon: -0.001475 },
  { lat: 55.948612, lon: -3.199913 },
];
/** The Observatory's own postcode, and somewhere near its middle. */
const POSTCODE = "SE10 8XJ";
const MIDDLE = { latitude: 51.477936, longitude: -0.000835 };
/** Any of it with more than two decimals, or as metres on the national grid (TQ 388 773 and NT 251 734). */
const FORBIDDEN = [/51\.47\d/, /0\.00[01]\d/, /55\.94\d/, /3\.19\d/, /\b5388\d\d\b/, /\b1773\d\d\b/, /\b3251\d\d\b/, /\b6734\d\d\b/, /se10\W{0,3}8xj/i];

const POSTCODES = "https://api.postcodes.io/postcodes";

test("the UK's upstreams never learn where a pin is, and nothing keeps a postcode", async () => {
  logged();
  stub(POSTCODES, () => Response.json({ status: 200, result: [{ query: POSTCODE, result: MIDDLE }] }));
  const send = async (path: string, body: unknown) => {
    const headers = { "content-type": "application/json", "cf-connecting-ip": "192.0.2.77" };
    const response = await api().fetch(path, { method: "POST", headers, body: JSON.stringify(body) });
    return { status: response.status, json: (await response.json()) as any };
  };

  const found = await send("/v1/places/search", { region: "gb", text: "se10 8xj" });
  expect(found.json.places[0].centre).toEqual({ lat: MIDDLE.latitude, lon: MIDDLE.longitude });
  for (const pin of PINS) {
    for (const path of ["/v1/patches/preview", "/v1/patches"]) expect((await send(path, { pin })).status).toBeLessThan(500);
  }
  await jobs().scheduled({ cron: "*/5 * * * *" });
  const lines: string[] = [];
  await eventually(() => {
    lines.push(...logged());
    expect(lines.join("\n")).toContain("gb.lidar");
  });
  await sleep(1_000);
  const logs = [...lines, ...logged()].join("\n");

  // One service is told the postcode, in a body.
  const [told, ...others] = seen.map(({ url, body }) => ({ url, body }));
  expect(told).toEqual({ url: POSTCODES, body: JSON.stringify({ postcodes: [POSTCODE] }) });
  const asked = others.map(({ url, body }) => url + body).join("\n");
  expect(asked, "the scans were asked for").toMatch(/environment\.data\.gov\.uk/);
  expect(asked, "the scans were asked for").toMatch(/srsp-open-data/);

  const { CACHE, FILES } = await api().getEnv();
  const tables = await rows<{ name: string }>("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '\\_%' ESCAPE '\\'");
  const kept: unknown[] = [];
  for (const { name } of tables) kept.push(await rows(`SELECT * FROM "${name}"`));
  kept.push((await CACHE.list()).keys, (await FILES.list()).objects.map(({ key }) => key));
  for (const [where, text] of Object.entries({ asked, logs, kept: JSON.stringify(kept) })) {
    for (const secret of FORBIDDEN) expect(text, where).not.toMatch(secret);
  }
}, 60_000);
