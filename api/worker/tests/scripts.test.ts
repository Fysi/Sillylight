/** The scripts around the Worker, and what the wrangler files promise. Nothing here talks to Cloudflare. */
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "vitest";
import { experimental_readRawConfig } from "wrangler";
import { checkVersion, pinnedVersion } from "../scripts/build.mjs";
import { deploy, hasMadeUpParts, problems } from "../scripts/deploy.mjs";
import { mistakes } from "../scripts/openapi.mjs";

const here = join(import.meta.dirname, "..");
const read = (file: string): any => experimental_readRawConfig({ config: join(here, file) }).rawConfig;
const FILES = ["wrangler.api.jsonc", "wrangler.jobs.jsonc"];

// ---- The build ----

test("the version of the build tool comes from the crate, and a different tool is refused", () => {
  const cargo = readFileSync(join(here, "../Cargo.toml"), "utf8");
  expect(cargo).toContain(`worker = { version = "=${pinnedVersion(cargo)}"`);
  expect(() => pinnedVersion('worker = { version = "0.9.0" }')).toThrow("must pin the worker crate exactly");

  const tool = join(mkdtempSync(join(tmpdir(), "sillylight-")), "worker-build");
  writeFileSync(tool, "#!/bin/sh\necho 0.10.0\n");
  chmodSync(tool, 0o755);
  expect(() => checkVersion(tool, "0.10.0")).not.toThrow();
  expect(() => checkVersion(tool, "0.9.0")).toThrow(/is version 0\.10\.0, but .* pins the worker crate to 0\.9\.0/);
});

// ---- The wrangler files ----

test("neither Worker logs addresses, queries or invocations", () => {
  for (const file of FILES) {
    expect(read(file).observability, file).toEqual({
      redact_query_string: true,
      logs: { enabled: true, invocation_logs: false },
      traces: { enabled: false },
    });
  }
});

test("both Workers share one store, and staging is the only environment", () => {
  const [api, jobs] = FILES.map((file) => read(file));
  for (const raw of [api, jobs]) expect(Object.keys(raw.env)).toEqual(["staging"]);
  for (const kind of ["vars", "d1_databases", "kv_namespaces", "r2_buckets", "analytics_engine_datasets"]) {
    expect(jobs.env.staging[kind], kind).toEqual(api.env.staging[kind]);
  }
  expect(jobs.env.staging.queues.producers).toEqual(api.env.staging.queues.producers);
  expect([jobs.main, jobs.compatibility_date]).toEqual([api.main, api.compatibility_date]);
  expect([api.env.staging.triggers, api.env.staging.queues.consumers]).toEqual([undefined, undefined]);
  expect([jobs.env.staging.workers_dev, jobs.env.staging.preview_urls]).toEqual([false, false]);
});

test("one job at a time, tried again, and then put on the dead queue", () => {
  const { queues, triggers } = read("wrangler.jobs.jsonc").env.staging;
  const [work, dead] = queues.consumers;
  expect(work).toMatchObject({ queue: queues.producers[0].queue, max_batch_size: 1, dead_letter_queue: dead.queue });
  expect(work.max_retries).toBeGreaterThan(0);
  expect(dead).toMatchObject({ max_batch_size: 1 });
  expect(dead.dead_letter_queue).toBeUndefined();
  const marker = /"(sillylight-weather-dead[^"]*)"/.exec(readFileSync(join(here, "src/jobs.rs"), "utf8"))![1]!;
  expect([dead.queue.startsWith(marker), work.queue.startsWith(marker)]).toEqual([true, false]);
  expect(triggers.crons).toEqual(["*/5 * * * *"]);
});

test("sixty ordinary requests a minute and ten costly ones", () => {
  const limits = read("wrangler.api.jsonc").env.staging.ratelimits;
  expect(limits.map(({ name, simple }: any) => [name, simple])).toEqual([
    ["ORDINARY_LIMIT", { limit: 60, period: 60 }],
    ["COSTLY_LIMIT", { limit: 10, period: 60 }],
  ]);
  expect(limits[0].namespace_id).not.toBe(limits[1].namespace_id);
});

// ---- Secrets ----

test("CI finds a secret in commits that are already on GitHub", () => {
  const repo = mkdtempSync(join(tmpdir(), "sillylight-"));
  const git = (...args: string[]) =>
    execFileSync("git", ["-c", "user.name=test", "-c", "user.email=test@example.com", ...args], { cwd: repo });
  const scan = (env: object) =>
    spawnSync("python3", [join(here, "../../scripts/scan-secrets")], { cwd: repo, encoding: "utf8", env: { PATH: process.env.PATH, ...env } });
  git("init", "-q");
  // Shaped like a Google key. The second commit takes it out again, which does not make it secret again.
  writeFileSync(join(repo, "app.txt"), `AIza${"A".repeat(35)}`);
  git("add", ".");
  git("commit", "-qm", "with a key");
  writeFileSync(join(repo, "app.txt"), "nothing");
  git("commit", "-qam", "without");
  expect(scan({}).stderr).toContain("app.txt: Google API key");
  // A checkout in CI has every commit on a remote branch.
  git("update-ref", "refs/remotes/origin/main", "HEAD");
  expect(scan({}).status, "only what is new, on a developer's machine").toBe(0);
  expect(scan({ CI: "true" })).toMatchObject({ status: 1, stderr: expect.stringContaining("app.txt: Google API key") });

  // Whoever merges can add something of their own, and git leaves that out unless it is asked.
  git("checkout", "-q", "--orphan", "clean");
  git("commit", "-qm", "a new history");
  git("checkout", "-qb", "side");
  git("commit", "-q", "--allow-empty", "-m", "side");
  git("checkout", "-q", "clean");
  git("merge", "-q", "--no-ff", "--no-commit", "side");
  writeFileSync(join(repo, "merged.txt"), `AIza${"B".repeat(35)}`);
  git("add", ".");
  git("commit", "-qm", "merge");
  git("rm", "-q", "merged.txt");
  git("commit", "-qm", "without");
  expect(scan({ CI: "true" })).toMatchObject({ status: 1, stderr: expect.stringContaining("merged.txt: Google API key") });
});

test("CI runs other people's actions at a fixed commit, because a tag can be moved", () => {
  const ci = readFileSync(join(here, "../../.github/workflows/ci.yml"), "utf8");
  const used = [...ci.matchAll(/uses: (.+)/g)].map(([, action]) => action);
  expect(used.length).toBeGreaterThan(5);
  expect(used.filter((action) => !/^[\w./-]+@[0-9a-f]{40} # v\d+\.\d+\.\d+$/.test(action!))).toEqual([]);
});

// ---- Deploying ----

const DATABASE = "0f0f0f0f-1111-4222-8333-444444444444";
const NAMESPACE = "0123456789abcdef0123456789abcdef";

/** The two files as they will be once the owner has created everything. */
function created(file: string) {
  const raw = structuredClone(read(file));
  raw.env.staging.d1_databases[0].database_id = DATABASE;
  raw.env.staging.kv_namespaces[0].id = NAMESPACE;
  return raw;
}

/** Deploys to an account that is only a list of names, and gives back what was run. */
function pretend(change: { file?: (raw: any) => void; database?: string; namespace?: string; wasm?: string } = {}) {
  const ran: string[] = [];
  const wrangler = (...args: string[]) => {
    ran.push(args.join(" "));
    if (args[0] === "d1" && args[1] === "list") {
      return JSON.stringify([{ uuid: DATABASE, name: change.database ?? "sillylight-weather-staging" }]);
    }
    if (args[0] === "kv") {
      return JSON.stringify([{ id: NAMESPACE, title: change.namespace ?? "sillylight-weather-cache-staging" }]);
    }
    return "";
  };
  const file = (name: string) => {
    const raw = created(name);
    change.file?.(raw);
    return raw;
  };
  let error = "";
  try {
    deploy({ read: file, build: () => ran.push("build"), wasm: () => Buffer.from(change.wasm ?? "\0asm"), wrangler });
  } catch (thrown) {
    error = (thrown as Error).message;
  }
  return { ran, error };
}

const LOOKS = ["d1 list --json", "kv namespace list"];

test("a deployment looks first, then builds, then the database, then the jobs, then the API", () => {
  expect(pretend()).toEqual({
    error: "",
    ran: [
      ...LOOKS,
      "build",
      "d1 migrations apply DB --remote --env staging --config wrangler.api.jsonc",
      "deploy --env staging --config wrangler.jobs.jsonc",
      "deploy --env staging --config wrangler.api.jsonc",
    ],
  });
});

test("nothing runs while a name is not ours", () => {
  const changes: ((staging: any, raw: any) => void)[] = [
    (_, raw) => (raw.name = "sillylight"),
    (staging) => (staging.name = "sillylight"),
    (staging) => (staging.name = "sillylight-weather"),
    (staging) => (staging.name = "sillylight-weather-api-staging\nx"),
    (staging) => (staging.name = null),
    (staging) => (staging.d1_databases[0].database_name = "sillylight"),
    (staging) => (staging.r2_buckets[0].bucket_name = "sillylight-photos"),
    (staging) => (staging.queues.producers[0].queue = "jobs"),
    (staging) => (staging.queues.consumers = [{ queue: "sillylight-queue" }]),
    (staging) => (staging.queues.consumers = [{ queue: "sillylight-weather-jobs", dead_letter_queue: "dead" }]),
    (staging) => (staging.analytics_engine_datasets[0].dataset = "sillylight_weather"),
    (staging) => (staging.kv_namespaces[0].id = "not-created-yet"),
    (staging) => (staging.d1_databases[0].database_id = "not-created-yet"),
  ];
  for (const change of changes) {
    const { ran, error } = pretend({ file: (raw) => change(raw.env.staging, raw) });
    expect(ran, String(change)).toEqual([]);
    expect(error, String(change)).toContain("nothing was deployed");
  }
});

test("WeatherNext 3 cannot be turned off in one of the two Workers only", () => {
  for (const half of ["sillylight-weather-api", "sillylight-weather-jobs"]) {
    const { ran, error } = pretend({
      file: (raw) => {
        if (raw.name === half) raw.env.staging.vars.WN3_ENABLED = "false";
      },
    });
    expect(ran, half).toEqual([]);
    expect(error, half).toContain("WN3_ENABLED is not the same in both files");
  }
  const { error } = pretend({ file: (raw) => (raw.env.staging.vars.WN3_ENABLED = "false") });
  expect(error).toBe("");
});

test("a setting that nobody checks is refused, wherever it is", () => {
  const changes: ((staging: any, raw: any) => void)[] = [
    (staging) => (staging.routes = ["sillylight.example/*"]),
    (staging) => (staging.services = [{ binding: "OTHER", service: "sillylight" }]),
    (staging) => (staging.kv_namespaces[0].preview_id = NAMESPACE),
    (staging) => (staging.r2_buckets[0].remote = true),
    (_, raw) => (raw.kv_namespaces = [{ binding: "X", id: NAMESPACE }]),
    (_, raw) => (raw.env.production = raw.env.staging),
    (staging) => (staging.queues = []),
    (staging) => Object.defineProperty(staging, "constructor", { value: "x", enumerable: true }),
  ];
  for (const change of changes) {
    const { ran, error } = pretend({ file: (raw) => change(raw.env.staging, raw) });
    expect(ran, String(change)).toEqual([]);
    expect(error, String(change)).toMatch(/is not a setting|has the wrong shape/);
  }
});

test("an id that belongs to the other project is refused", () => {
  // The other project's KV namespace has this title.
  const { ran, error } = pretend({ namespace: "sillylight" });
  expect([ran, error]).toEqual([LOOKS, expect.stringContaining("the KV id of CACHE belongs to something else")]);
  expect(pretend({ database: "sillylight" }).ran).toEqual(LOOKS);
  expect(pretend({ database: "sillylight-weather-other" }).ran).toEqual(LOOKS);
});

test("a build with made-up data in it is not deployed", () => {
  expect(hasMadeUpParts(readFileSync(join(here, "build/test/index_bg.wasm")))).toBe(true);
  const { ran, error } = pretend({ wasm: "\0asm en-x-test" });
  expect([ran, error]).toEqual([[...LOOKS, "build"], expect.stringContaining("made-up test data")]);
});

test("the files are fine apart from the ids that do not exist yet", () => {
  for (const file of FILES) {
    expect(problems(created(file), file)).toEqual([]);
    expect(problems(read(file), file).filter((line) => !line.includes("is not the id of"))).toEqual([]);
  }
});

// ---- OpenAPI ----

test("a mistake in the API description is found, inside a schema or outside", async () => {
  const document = () => JSON.parse(readFileSync(join(here, "../openapi.json"), "utf8"));
  expect(await mistakes(document())).toEqual([]);
  const changes: ((raw: any) => void)[] = [
    (raw) => delete raw.paths["/healthz"].get.responses["200"].description,
    (raw) => (raw.components.schemas.Pin.type = "objekt"),
    (raw) => (raw.paths["/v1/forecast"].get.parameters[0].schema.type = "float"),
    (raw) => delete raw.components.schemas.Pin,
    (raw) => (raw.openapi = "3.0.3"),
  ];
  for (const change of changes) {
    const raw = document();
    change(raw);
    expect(await mistakes(raw), String(change)).not.toEqual([]);
  }
});
