import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { createTestHarness, experimental_readRawConfig } from "wrangler";

export const here = resolve(import.meta.dirname, "..");

export type Env = {
  DB: D1Database;
  CACHE: KVNamespace;
  FILES: R2Bucket;
  JOBS: Queue;
};

/** What workerd offers on a Worker and its types leave out. */
export type QueueEntry = {
  queue(
    name: string,
    messages: { id: string; timestamp: Date; attempts: number; body: unknown }[],
  ): Promise<{ outcome: string; explicitAcks: string[]; retryMessages: { msgId: string; delaySeconds?: number }[] }>;
};

type RawConfig = ReturnType<typeof experimental_readRawConfig>["rawConfig"];

/** Writes a changed copy of a Wrangler configuration into `build`, with paths from there, and says where it is. */
export function changed(config: string, name: string, change: (raw: RawConfig) => void): string {
  const { rawConfig } = experimental_readRawConfig({ config: join(here, config) });
  change(rawConfig);
  const path = join(here, `build/wrangler.${name}.json`);
  mkdirSync(join(here, "build"), { recursive: true });
  writeFileSync(path, JSON.stringify(rawConfig));
  return path;
}

/** The jobs Worker as it is deployed, but it gives up on a crashed job at once instead of over five minutes. */
const impatientJobs = () =>
  changed("wrangler.jobs.jsonc", "impatient", (raw) => {
    raw.main = "test/index.js";
    for (const consumer of raw.env!.staging!.queues!.consumers!) {
      consumer.retry_delay = 0;
      consumer.max_retries = 1;
    }
  });

/** Both Workers in workerd, built by `npm test` with the made-up country in them. */
export const server = createTestHarness({
  root: here,
  workers: [
    { configPath: "wrangler.api.jsonc", env: "staging", prebuiltWorkerDir: "build/test" },
    { configPath: impatientJobs(), env: "staging", prebuiltWorkerDir: "build/test" },
  ],
});

export const api = () => server.getWorker<Env>("sillylight-weather-api-staging");
export const jobs = () => server.getWorker<Env>("sillylight-weather-jobs-staging");

export async function start() {
  await server.listen();
  await api().applyD1Migrations("DB");
}

export type Op = { op: string; [field: string]: unknown };
export type Outcome = { ok?: any; error?: string };

/** Runs operations on the ports inside the API Worker, all at once. See src/made_up.rs. */
export async function together(...ops: Op[]): Promise<Outcome[]> {
  const response = await api().fetch("/probe", { method: "POST", body: JSON.stringify(ops) });
  const text = await response.text();
  if (!text.startsWith("[")) throw new Error(`probe: ${response.status} ${text}`);
  return JSON.parse(text);
}

/** Runs one operation and gives back its answer, or throws its error. */
export async function run(op: string, fields: Record<string, unknown> = {}): Promise<any> {
  const [outcome] = await together({ op, ...fields });
  if (outcome!.error !== undefined) throw new Error(outcome!.error);
  return outcome!.ok;
}

export async function rows<T = Record<string, unknown>>(sql: string, ...values: unknown[]): Promise<T[]> {
  const { DB } = await api().getEnv();
  return (await DB.prepare(sql).bind(...values).all<T>()).results;
}

/** Every line logged since the last look, by either Worker or the runtime. */
export function logged(): string[] {
  const lines = server.getLogs().map((log) => (typeof log.message === "string" ? log.message : JSON.stringify(log)));
  server.clearLogs();
  return lines;
}

/** The lines that are JSON objects, which is every line of ours. */
export function records(): Record<string, any>[] {
  return logged().flatMap((line) => {
    try {
      const value = JSON.parse(line);
      return value && typeof value === "object" ? [value] : [];
    } catch {
      return [];
    }
  });
}

/** Repeats `check` until it stops throwing, or fails with its last error. */
export async function eventually<T>(check: () => Promise<T> | T, ms = 20_000): Promise<T> {
  const deadline = Date.now() + ms;
  for (;;) {
    try {
      return await check();
    } catch (error) {
      if (Date.now() > deadline) throw error;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  }
}
