import { setTimeout as sleep } from "node:timers/promises";
import { afterAll, beforeAll, beforeEach, expect, test } from "vitest";
import "./internet";
import { api, eventually, jobs, logged, records, rows, run, server, start } from "./harness";

beforeAll(start);
beforeEach(() => void logged());
afterAll(() => server.close());

const QUEUE = "sillylight-weather-jobs-staging";
const DEAD = "sillylight-weather-dead-staging";
const probe = (job: unknown) => ({ kind: "region", region: "probe", job });

/** What workerd offers on a Worker and its types leave out. */
type QueueEntry = {
  queue(
    name: string,
    messages: { id: string; timestamp: Date; attempts: number; body: unknown }[],
  ): Promise<{ outcome: string; explicitAcks: string[]; retryMessages: { msgId: string; delaySeconds?: number }[] }>;
};

/** Hands messages to the jobs Worker as Cloudflare does, and gives back what it told the queue about each. */
async function deliver(queue: string, messages: { body: unknown; attempts?: number }[]) {
  const worker = (await jobs().getExport()) as unknown as QueueEntry;
  const batch = messages.map(({ body, attempts = 1 }, n) => ({ id: `m${n}`, timestamp: new Date(), attempts, body }));
  const result = await worker.queue(queue, batch);
  const told = (id: string) => {
    if (result.explicitAcks.includes(id)) return "ack";
    return result.retryMessages.find((retry) => retry.msgId === id)?.delaySeconds ?? "nothing";
  };
  return { outcome: result.outcome, told: batch.map(({ id }) => told(id)) };
}

test("each message in a batch is settled on its own", async () => {
  const bodies = [{ note: "good" }, "storage", { limited: 600 }, "hopeless", { note: "also_good" }];
  const messages = bodies.map((job) => ({ body: JSON.stringify(probe(job)) }));
  // 30 seconds after a first failure, 600 because the provider said so, and no use trying the hopeless one again.
  expect(await deliver(QUEUE, messages)).toEqual({ outcome: "ok", told: ["ack", 30, 600, "ack", "ack"] });
  expect(await deliver(QUEUE, [{ body: JSON.stringify(probe("storage")), attempts: 4 }])).toEqual({ outcome: "ok", told: [240] });
  expect((await run("states", { prefix: "probe." })).map(([key]: [string]) => key)).toEqual(["probe.also_good", "probe.good"]);
  const lines = await eventually(() => {
    const seen = records().filter((line) => line.event === "job");
    expect(seen.length).toBeGreaterThan(0);
    return seen;
  });
  expect(lines.map((line) => [line.job, line.error])).toEqual([
    ["probe.note", ""],
    ["probe.storage", "storage failed: probe"],
    ["probe.limited", "probe: refused, over its limit"],
    ["probe.hopeless", "not found"],
    ["probe.note", ""],
    ["probe.storage", "storage failed: probe"],
  ]);
});

test("waiting for a turn is not a failed try", async () => {
  // Twelve files of the laser scan wait for each other longer than five retries last.
  const busy = (name: string) => JSON.stringify(probe({ busy: name }));
  // One that failed before may be waiting for a lease that it left behind itself, so its tries still count.
  expect((await deliver(QUEUE, [{ body: busy("failed_before"), attempts: 2 }])).told).toEqual([60]);
  // More than 60 files in an hour are more than the Agency would like, and the rest wait for the next hour.
  const paced = { body: JSON.stringify(probe({ paced: 3600 })) };
  expect((await deliver(QUEUE, [paced, { ...paced, attempts: 2 }])).told).toEqual(["ack", 3600]);
  logged();
  expect((await deliver(QUEUE, [{ body: busy("waits") }])).told).toEqual(["ack"]);
  const lines: Record<string, any>[] = [];
  await eventually(() => {
    lines.push(...records().filter((line) => line.job === "probe.busy"));
    expect(lines).toHaveLength(2);
  }, 45_000);
  expect(lines.map((line) => [line.attempt, line.error !== ""])).toEqual([[1, true], [1, false]]);
}, 60_000);

test("a message nobody can read is put aside without quoting it", async () => {
  const messages = [
    "51.4779123,-0.0015 SE10 9NF",
    { kind: "refresh_outlook", cell: "51.4779123,-0.0015" },
    '{"kind":"refresh_outlook","cell":"51.4779123,-0.0015"}',
    '{"kind":"region","region":"SE10 9NF","job":{"51.4779123":1}}',
    new Uint8Array([1, 2, 3]),
  ];
  const { told } = await deliver(QUEUE, messages.map((body) => ({ body })));
  expect(told).toEqual(Array(5).fill("ack"));
  await deliver(DEAD, messages.map((body) => ({ body })));
  const kept = await run("states", { prefix: "jobs.dead." });
  expect(kept.map(([, value]: [string, string]) => value)).toEqual(["unreadable", "unreadable", "unreadable", "?.?", "unreadable"]);
  await sleep(50);
  const everything = logged().join("\n") + JSON.stringify(kept);
  expect(everything).toContain("unreadable job");
  expect(everything).not.toMatch(/51\.4779|SE10|9NF/);
  await rows("DELETE FROM states");
});

test("a job that keeps crashing is given up and counted, and the others still run", async () => {
  await run("send", { jobs: [probe({ panic: "SE10 9NF" }), probe({ note: "after" }), probe({ note: "last" })] });
  const lines: Record<string, any>[] = [];
  const dead = await eventually(async () => {
    lines.push(...records());
    const found = await run("states", { prefix: "jobs.dead." });
    expect(found).toHaveLength(1);
    return found;
  });
  expect(dead[0][1]).toBe("probe.panic");
  await eventually(async () => {
    expect((await run("states", { prefix: "probe." })).map(([key]: [string]) => key)).toEqual(expect.arrayContaining(["probe.after", "probe.last"]));
  });
  await sleep(100);
  lines.push(...records());
  expect(lines.filter((line) => line.event === "panic")).toHaveLength(2);
  expect(lines).toContainEqual({ event: "jobs.dead", jobs: 1 });
  expect(lines).toContainEqual(expect.objectContaining({ event: "dead", job: "probe.panic", error: "" }));
  expect(JSON.stringify(lines)).not.toContain("SE10");
}, 60_000);

test("old dead jobs are forgotten when a new one comes", async () => {
  await rows("DELETE FROM states");
  const month = 30 * 86_400;
  const now = Math.floor(Date.now() / 1000);
  await run("set_state", { key: "jobs.dead.old", value: "x.y", now: now - month - 60 });
  await run("set_state", { key: "jobs.dead.recent", value: "x.y", now: now - month + 60 });
  await deliver(DEAD, [{ body: JSON.stringify({ kind: "tidy" }) }]);
  expect((await run("states", { prefix: "jobs.dead." })).map(([key]: [string]) => key)).toEqual(["jobs.dead.m0", "jobs.dead.recent"]);
});

test("a dead job is kept on its queue while the database is away", async () => {
  const { DB } = await api().getEnv();
  await DB.exec("ALTER TABLE states RENAME TO states_away");
  try {
    expect((await deliver(DEAD, [{ body: "x", attempts: 2 }])).told).toEqual([60]);
  } finally {
    await DB.exec("ALTER TABLE states_away RENAME TO states");
  }
});

test("jobs go out in batches that the platform accepts", async () => {
  const count = async (n: number) => {
    let seen = 0;
    await eventually(() => {
      seen += records().filter((line) => line.event === "job" && line.job === "probe.note").length;
      expect(seen).toBe(n);
    });
  };
  // More than 100 messages, and then more than 256 KB.
  await run("send_many", { count: 230, bytes: 1 });
  await count(230);
  await run("send_many", { count: 7, bytes: 100_000 });
  await count(7);
  await expect(run("send_many", { count: 1, bytes: 128_000 })).rejects.toThrow('Internal("job too big for the queue")');
  await run("send", { jobs: [] });
}, 60_000);

test("the cron plans, the queue runs, and a due moment gets its look", async () => {
  await rows("DELETE FROM leases");
  const now = Math.floor(Date.now() / 1000);
  await run("add_install", { id: "i", token_hash: "h", now });
  const window = { from: now + 86_400, to: now + 90_000 };
  await run("add_moment", { id: "due", install_id: "i", ...window, created_at: now, next_check_at: now, limit: 20 });

  expect((await jobs().scheduled({ cron: "*/5 * * * *" })).outcome).toBe("ok");
  const lines: Record<string, any>[] = [];
  await eventually(() => {
    lines.push(...records());
    const ran = lines.filter((line) => line.event === "job").map((line) => [line.job, line.error]);
    expect(ran).toEqual(expect.arrayContaining([["check_moments", ""], ["tidy", ""]]));
  });
  const moment = await run("moment", { install_id: "i", id: "due" });
  expect(moment.next_check_at).toBeGreaterThan(now);
  expect(JSON.parse(moment.progress)).not.toEqual({});
  expect(lines).toContainEqual(expect.objectContaining({ event: "tidy", moments: 0, installs: 0 }));

  // The tidying is for tomorrow now.
  await jobs().scheduled({ cron: "*/5 * * * *" });
  await sleep(500);
  expect(records().filter((line) => line.job === "tidy")).toEqual([]);
});

test("a cron that fails leaves a fault in the log", async () => {
  const { DB } = await api().getEnv();
  await DB.exec("ALTER TABLE moments RENAME TO moments_away");
  try {
    await jobs().scheduled({ cron: "*/5 * * * *" });
    await sleep(50);
    expect(records()).toContainEqual({
      event: "fault",
      what: "plan.moments",
      error: "storage failed: d1: no such table, so a migration is missing",
    });
  } finally {
    await DB.exec("ALTER TABLE moments_away RENAME TO moments");
  }
});
