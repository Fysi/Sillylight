/** The build that is deployed, in both Workers. The other tests use one with a made-up country in it. */
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";
import { afterAll, beforeAll, expect, test } from "vitest";
import { createTestHarness } from "wrangler";
import "./internet";
import { here } from "./harness";

const server = createTestHarness({
  root: here,
  workers: ["wrangler.api.jsonc", "wrangler.jobs.jsonc"].map((configPath) => ({ configPath, env: "staging" })),
});
beforeAll(async () => {
  await server.listen();
  await server.getWorker("sillylight-weather-api-staging").applyD1Migrations("DB");
});
afterAll(() => server.close());

test("it serves the UK and nothing made up", async () => {
  const api = server.getWorker("sillylight-weather-api-staging");
  const reply = await api.fetch("/v1/regions");
  expect(reply.status).toBe(200);
  const { regions } = (await reply.json()) as { regions: { id: string }[] };
  expect(regions.map((region) => region.id)).toEqual(["gb"]);
  expect((await api.fetch("/probe", { method: "POST", body: "[]" })).status).toBe(404);
  expect((await api.fetch("/v1/forecast?lat=42.5&lon=-35.5")).status).toBe(404);
});

test("its cron runs and its jobs are done", async () => {
  const jobs = server.getWorker("sillylight-weather-jobs-staging");
  expect((await jobs.scheduled({ cron: "*/5 * * * *" })).outcome).toBe("ok");
  await expect.poll(() => JSON.stringify(server.getLogs()), { timeout: 10_000 }).toContain("tidy");
  // There is no internet here, so jobs that download may say that. Everything of our own has to work.
  expect(JSON.stringify(server.getLogs())).not.toMatch(/"panic|storage failed|internal error/);
});

test("it fits", () => {
  const wasm = readFileSync(join(here, "build/ship/index_bg.wasm"));
  // Cloudflare's limit is 10 MB compressed on the paid plan, and 3 MB on the free one.
  expect(gzipSync(wasm).length).toBeLessThan(3_000_000);
});
