/** The build that is deployed, in both Workers. The other tests use one with a made-up country in it. */
import { execFileSync } from "node:child_process";
import { statSync } from "node:fs";
import { join } from "node:path";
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

test("it stays small", () => {
  // It was 4.4 MB on 25 December 2026. Cloudflare takes 64 MiB, and no longer looks at the compressed size.
  expect(statSync(join(here, "build/ship/index_bg.wasm")).size).toBeLessThan(6_000_000);
});

test("it starts quickly", () => {
  const wrangler = (...args: string[]) =>
    execFileSync(process.execPath, ["node_modules/wrangler/bin/wrangler.js", ...args, "-c", "wrangler.api.jsonc", "--env", "staging"], {
      cwd: here,
      encoding: "utf8",
      env: { ...process.env, WRANGLER_HIDE_BANNER: "true", WRANGLER_SEND_METRICS: "false" },
    });
  // The profiler does not build Rust Workers, so it gets the bundle that a deploy would send.
  wrangler("deploy", "--dry-run", "--outfile", "build/startup.bundle");
  const said = wrangler("check", "startup", "--worker", "build/startup.bundle", "--outfile", "build/startup.cpuprofile");
  // Cloudflare refuses a Worker that needs a second. It was 19 to 49 ms in 20 runs on a busy machine.
  expect(Number(/Active: ([\d.]+) ms/.exec(said)?.[1]), said).toBeLessThan(300);
});
