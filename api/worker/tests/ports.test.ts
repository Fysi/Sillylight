import { setTimeout as sleep } from "node:timers/promises";
import { afterAll, beforeAll, expect, test } from "vitest";
import "./internet";
import { api, records, run, server, start, together } from "./harness";

beforeAll(start);
afterAll(() => server.close());

const MIB = 1024 * 1024;

// ---- Clock, ids and secrets ----

test("the clock is right, and ids and secrets are random", async () => {
  expect(Math.abs((await run("millis")) - Date.now())).toBeLessThan(5_000);
  const [a, b] = (await together({ op: "ids" }, { op: "ids" })).map((result) => result.ok);
  expect(a.id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  expect(a.secret).toMatch(/^[0-9a-f]{64}$/);
  expect(new Set([a.id, b.id, a.secret, b.secret]).size).toBe(4);
  expect(a.secret).not.toMatch(/0{16}/);
});

// ---- KV ----

test("the cache keeps a value, lists it and lets go of it", async () => {
  expect(await run("cache_get", { key: "c.a" })).toBeNull();
  await run("cache_put", { key: "c.a", value: "one", ttl_secs: 600 });
  await run("cache_put", { key: "c.a", value: "two", ttl_secs: 600 });
  await run("cache_put", { key: "c.b", value: "", ttl_secs: 600 });
  await run("cache_put", { key: "d", value: "x", ttl_secs: 600 });
  expect(await run("cache_get", { key: "c.a" })).toEqual({ size: 3, text: "two" });
  expect(await run("cache_get", { key: "c.b" })).toEqual({ size: 0, text: "" });
  expect(await run("cache_list", { prefix: "c." })).toEqual(["c.a", "c.b"]);
  await run("cache_delete", { key: "c.a" });
  await run("cache_delete", { key: "c.never" });
  expect(await run("cache_get", { key: "c.a" })).toBeNull();
});

test("a cached value is gone when its time is up, although KV itself keeps it for a minute", async () => {
  await run("cache_put", { key: "short", value: "x", ttl_secs: 1 });
  expect(await run("cache_get", { key: "short" })).not.toBeNull();
  await sleep(1_100);
  expect(await run("cache_get", { key: "short" })).toBeNull();
  const { CACHE } = await api().getEnv();
  expect(await CACHE.get("short")).toBe("x");
});

test("a cache entry that something else wrote counts as missing and can be replaced", async () => {
  const { CACHE } = await api().getEnv();
  await CACHE.put("odd.none", "x");
  await CACHE.put("odd.text", "x", { metadata: "soon" });
  await CACHE.put("odd.object", "x", { metadata: { expires: 1 } });
  for (const key of ["odd.none", "odd.text", "odd.object"]) {
    expect(await run("cache_get", { key }), key).toBeNull();
    await run("cache_put", { key, value: "good", ttl_secs: 60 });
    expect(await run("cache_get", { key }), key).toEqual({ size: 4, text: "good" });
  }
});

// ---- R2 ----

test("a file is written, read in ranges, listed and deleted", async () => {
  expect(await run("blob_get", { key: "f/none" })).toBeNull();
  expect(await run("blob_range", { key: "f/none", from: 0, to: 5 })).toBeNull();
  expect(await run("blob_range", { key: "f/none", from: 5, to: 5 })).toBeNull();
  await run("blob_put", { key: "f/a", value: "0123456789" });
  await run("blob_put", { key: "f/b", value: "" });
  await run("blob_put", { key: "g", value: "x" });
  expect(await run("blob_get", { key: "f/a" })).toEqual({ size: 10, text: "0123456789" });

  const range = async (from: number, to: number) => (await run("blob_range", { key: "f/a", from, to })).text;
  expect(await range(2, 5)).toBe("234");
  expect(await range(0, 10)).toBe("0123456789");
  // The same as a slice that is cut to the file, which is what sl-testkit does.
  expect(await range(8, 500)).toBe("89");
  expect(await range(10, 12)).toBe("");
  expect(await range(500, 600)).toBe("");
  expect(await range(3, 3)).toBe("");
  expect(await run("blob_range", { key: "f/a", from: 0, to: Number.MAX_SAFE_INTEGER - 1 })).toEqual({ size: 10, text: "0123456789" });

  expect(await run("blob_list", { prefix: "f/" })).toEqual(["f/a", "f/b"]);
  await run("blob_delete", { keys: ["f/a", "f/b", "f/none"] });
  await run("blob_delete", { keys: [] });
  expect(await run("blob_list", { prefix: "f/" })).toEqual([]);
});

test("an offset that JavaScript cannot count to does not bring the Worker down", async () => {
  await run("blob_put", { key: "far", value: "x" });
  const response = await api().fetch("/probe", {
    method: "POST",
    body: '[{"op":"blob_range","key":"far","from":18446744073709551614,"to":18446744073709551615}]',
  });
  expect(await response.json()).toEqual([{ ok: { size: 0, text: "" } }]);
});

test("a file in parts appears only when it is finished", async () => {
  const parts = [5 * MIB, 5 * MIB, 7];
  await run("blob_upload", { key: "big/never", parts, finish: false });
  expect(await run("blob_list", { prefix: "big/" })).toEqual([]);
  await run("blob_upload", { key: "big/whole", parts, finish: true });
  // Across the first seam, and the end.
  expect(await run("blob_range", { key: "big/whole", from: 5 * MIB - 3, to: 5 * MIB + 3 })).toEqual({ size: 6, text: "aaabbb" });
  expect(await run("blob_range", { key: "big/whole", from: 10 * MIB - 2, to: 11 * MIB })).toEqual({ size: 9, text: "bbccccccc" });
  // R2 refuses a part that is too small, and says so when the upload is finished.
  await expect(run("blob_upload", { key: "big/small", parts: [10, 10], finish: true })).rejects.toThrow("Storage(");
});

test("more than a thousand files can be deleted at once, and a thousand are listed", async () => {
  const { FILES } = await api().getEnv();
  const keys = Array.from({ length: 1_005 }, (_, n) => `many/${String(n).padStart(4, "0")}`);
  for (let at = 0; at < keys.length; at += 100) {
    await Promise.all(keys.slice(at, at + 100).map((key) => FILES.put(key, "x")));
  }
  expect(await run("blob_list", { prefix: "many/" })).toEqual(keys.slice(0, 1_000));
  await run("blob_delete", { keys });
  expect(await run("blob_list", { prefix: "many/" })).toEqual([]);
});

// ---- Limits ----

test("sixty ordinary requests a minute, ten costly ones, counted per caller", async () => {
  const allowed = async (pace: string, key: string, times: number) => {
    const results = await together(...Array.from({ length: times }, () => ({ op: "allow", pace, key })));
    return results.filter((result) => result.ok).length;
  };
  // The windows are clock minutes, so a second try covers a minute that ends in between.
  const first = [await allowed("costly", "a", 12), await allowed("ordinary", "a", 65)];
  if (first[0] !== 10 || first[1] !== 60) {
    expect([await allowed("costly", "a2", 12), await allowed("ordinary", "a2", 65)]).toEqual([10, 60]);
  }
  expect(await allowed("costly", "b", 1)).toBe(1);
});

// ---- Logs ----

test("events and faults are single lines of JSON", async () => {
  records();
  await run("event", { count: 7 });
  await run("fault", { what: "a" });
  await sleep(50);
  expect(records()).toEqual([
    { event: "probe", zebras: 7, apples: 1 },
    { event: "fault", what: "probe", error: "internal error: first" },
  ]);
});
