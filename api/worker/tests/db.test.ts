import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterAll, beforeAll, expect, test } from "vitest";
import "./internet";
import { api, here, rows, run, server, start, together } from "./harness";

beforeAll(start);
afterAll(() => server.close());

/** 25 December 2026, 12:00 UTC. The tables take any time, so no test waits for one. */
const NOON = 1_798_200_000;
const MINUTE = 60;
const HOUR = 3600;
const DAY = 86_400;
/** Times that a crowd asks at once. Enough to interleave, few enough for a slow machine. */
const CROWD = 12;

const crowd = <T>(make: (n: number) => T) => Array.from({ length: CROWD }, (_, n) => make(n));

/** Half of the crowd inside one request, half in requests of their own. */
async function race(make: (n: number) => { op: string; [field: string]: unknown }) {
  const all = crowd(make);
  const inside = together(...all.slice(0, CROWD / 2));
  const apart = all.slice(CROWD / 2).map((op) => together(op));
  return [...(await inside), ...(await Promise.all(apart)).flat()];
}

test("a state row is replaced, listed by prefix in order and forgotten by age", async () => {
  expect(await run("state", { key: "s.none" })).toBeNull();
  await run("set_state", { key: "s.b", value: "old", now: NOON - 1 });
  await run("set_state", { key: "s.b", value: "new", now: NOON });
  await run("set_state", { key: "s.a", value: "é", now: NOON - 10 });
  await run("set_state", { key: "s", value: "shorter than the prefix", now: 0 });
  await run("set_state", { key: "s_x", value: "the _ is not a wildcard", now: 0 });
  await run("set_state", { key: "t.a", value: "another prefix", now: 0 });

  expect(await run("state", { key: "s.b" })).toEqual(["s.b", "new", NOON]);
  expect(await run("states", { prefix: "s." })).toEqual([
    ["s.a", "é", NOON - 10],
    ["s.b", "new", NOON],
  ]);
  expect(await run("forget_states", { prefix: "s.", before: NOON })).toBe(1);
  expect((await run("states", { prefix: "" })).map(([key]: [string]) => key)).toEqual(["s", "s.b", "s_x", "t.a"]);
});

test("one of a crowd gets the lease, and the next one when it runs out", async () => {
  const won = (await race(() => ({ op: "lease", key: "l", secs: 60, now: NOON }))).filter((r) => r.ok);
  expect(won).toHaveLength(1);
  expect(await run("lease", { key: "l", secs: 60, now: NOON + 59 })).toBe(false);
  expect(await run("lease", { key: "l", secs: 60, now: NOON + 60 })).toBe(true);
  await run("release", { key: "l" });
  expect(await run("lease", { key: "l", secs: 10, now: NOON + 60 })).toBe(true);
  expect(await run("forget_leases", { before: NOON + 70 })).toBe(0);
  expect(await run("forget_leases", { before: NOON + 71 })).toBe(1);
});

test("a crowd cannot spend more than the allowance", async () => {
  const spend = { op: "spend", account: "crowd", cost: 3, minute: 10, hour: 100, day: 100, now: NOON };
  const results = await race(() => spend);
  expect(results.filter((r) => r.ok === "granted")).toHaveLength(3);
  expect(results.filter((r) => r.ok === NOON + MINUTE)).toHaveLength(CROWD - 3);
  expect(await run("spent_today", { account: "crowd", now: NOON })).toBe(9);
});

test("spending is all or nothing over the minute, the hour and the day", async () => {
  // The same story as in sl-testkit, which the rest of the code is tested with.
  const spend = (cost: number, now: number) =>
    run("spend", { account: "a", cost, minute: 10, hour: 15, day: 20, now });
  expect(await spend(8, NOON)).toBe("granted");
  expect(await spend(3, NOON)).toBe(NOON + MINUTE);
  expect(await spend(2.5, NOON + 59)).toBe(NOON + MINUTE);
  expect(await spend(7, NOON + MINUTE)).toBe("granted");
  expect(await spend(1, NOON + 2 * MINUTE)).toBe(NOON + HOUR);
  expect(await spend(6, NOON + HOUR)).toBe(NOON + DAY / 2);
  expect(await run("spent_today", { account: "a", now: NOON })).toBe(15);
  expect(await run("spent_today", { account: "a", now: NOON + DAY / 2 })).toBe(0);
  expect(await run("spent_today", { account: "nobody", now: NOON })).toBe(0);
});

test("a hold refuses everything and is never shortened", async () => {
  const spend = (now: number) => run("spend", { account: "h", cost: 1, minute: 9, hour: 9, day: 9, now });
  await Promise.all([9000, 8000, 100].map((secs) => run("hold", { account: "h", until: NOON + secs })));
  expect(await spend(NOON)).toBe(NOON + 9000);
  expect(await spend(NOON + 8999)).toBe(NOON + 9000);
  expect(await run("spent_today", { account: "h", now: NOON })).toBe(0);
  expect(await spend(NOON + 9000)).toBe("granted");

  // A minute, an hour and a day row of its own, and the hold.
  await run("forget_spent", { before: NOON + 9000 });
  expect(await rows("SELECT count(*) AS n FROM holds WHERE account = 'h'")).toEqual([{ n: 1 }]);
  await run("forget_spent", { before: NOON + 3 * DAY });
  expect(await rows("SELECT 1 FROM holds UNION ALL SELECT 1 FROM spent")).toEqual([]);
});

/** An install watches the same thing only once, so every id has a start of its own. */
const moment = (id: string, install_id: string, next_check_at: number, created_at = NOON) => ({
  id,
  install_id,
  from: NOON + DAY - [...id].reduce((sum, letter) => sum + letter.charCodeAt(0), 0),
  to: NOON + DAY + 3 * HOUR,
  created_at,
  next_check_at,
});
const watch = (...of: Parameters<typeof moment>) => run("add_moment", { ...moment(...of), limit: 20 });

test("an install owns its moments and nobody else sees them", async () => {
  await run("add_install", { id: "i1", token_hash: "hash1", now: NOON });
  await run("add_install", { id: "i2", token_hash: "hash2", now: NOON });
  expect(await run("install_by_token", { token_hash: "hash1" })).toBe("i1");
  expect(await run("install_by_token", { token_hash: "hash" })).toBeNull();

  await watch("m1", "i1", NOON + HOUR, NOON);
  await watch("m2", "i1", NOON + HOUR, NOON + 5);
  await watch("m3", "i1", NOON + HOUR, NOON);
  const ids = async (install_id: string) => (await run("moments_of", { install_id })).map((m: any) => m.id);
  expect(await ids("i1")).toEqual(["m2", "m3", "m1"]);
  expect(await ids("i2")).toEqual([]);

  expect(await run("moment", { install_id: "i1", id: "m1" })).toEqual({
    ...moment("m1", "i1", NOON + HOUR),
    region: "xx",
    cell: "42.50,-35.50",
    kind: "stays_dry",
    progress: "{}",
  });
  expect(await run("moment", { install_id: "i2", id: "m1" })).toBeNull();
  expect(await run("delete_moment", { install_id: "i2", id: "m1" })).toBe(false);
  expect(await run("delete_moment", { install_id: "i1", id: "m1" })).toBe(true);
  expect(await run("delete_moment", { install_id: "i1", id: "m1" })).toBe(false);

  await run("save_progress", { id: "m2", progress: '{"looks":1}', next_check_at: NOON + 2 * HOUR });
  const saved = await run("moment", { install_id: "i1", id: "m2" });
  expect([saved.progress, saved.next_check_at]).toEqual(['{"looks":1}', NOON + 2 * HOUR]);
});

test("a crowd claims each due moment once, longest overdue first", async () => {
  await rows("DELETE FROM moments");
  await run("add_install", { id: "c", token_hash: "hash-c", now: NOON });
  for (const [id, due] of [["late", 30], ["latest", 90], ["due", 0], ["early", -1]] as const) {
    await watch(id, "c", NOON - due);
  }
  expect(await run("any_moment_due", { now: NOON - 91 })).toBe(false);
  expect(await run("any_moment_due", { now: NOON - 90 })).toBe(true);
  const first = await run("claim_moment", { now: NOON, again_at: NOON + 1800 });
  expect([first.id, first.next_check_at]).toEqual(["latest", NOON + 1800]);

  const claims = await race(() => ({ op: "claim_moment", now: NOON, again_at: NOON + 1800 }));
  expect(claims.map((claim) => claim.ok?.id).filter(Boolean).sort()).toEqual(["due", "late"]);
  expect(await run("any_moment_due", { now: NOON })).toBe(false);

  expect(await run("forget_moments", { before: NOON + DAY + 3 * HOUR })).toBe(0);
  expect(await run("forget_moments", { before: NOON + DAY + 3 * HOUR + 1 })).toBe(4);
});

test("a crowd cannot watch more than the limit, or the same thing twice", async () => {
  await run("add_install", { id: "w", token_hash: "hash-w", now: NOON });
  const same = await race((n) => ({ op: "add_moment", ...moment("one", "w", NOON), id: `same${n}`, limit: 20 }));
  expect(same.filter((r) => r.ok)).toHaveLength(1);
  const others = await race((n) => ({ op: "add_moment", ...moment(`other${n}`, "w", NOON), limit: 3 }));
  expect(others.filter((r) => r.ok)).toHaveLength(2);
});

test("a crowd cannot report more than the limit", async () => {
  await run("add_install", { id: "r", token_hash: "hash-r", now: NOON });
  const report = (n: number, since: number) => ({ id: `r${n}`, install_id: "r", made_at: NOON, limit: 3, since });
  const results = await race((n) => ({ op: "add_report", ...report(n, NOON - DAY) }));
  expect(results.filter((r) => r.ok)).toHaveLength(3);
  // Newer than `since`, so one made in that very second does not count.
  expect(await run("add_report", report(98, NOON))).toBe(true);
  expect(await run("forget_reports", { before: NOON })).toBe(0);
  expect(await run("forget_reports", { before: NOON + 1 })).toBe(4);
});

test("nothing can be added to an install that is gone", async () => {
  await expect(watch("orphan", "gone", NOON)).rejects.toThrow("NotFound");
  const report = { id: "orphan", install_id: "gone", made_at: NOON, limit: 3, since: 0 };
  await expect(run("add_report", report)).rejects.toThrow("NotFound");
});

test("deleting an install leaves nothing of it in any table", async () => {
  for (const id of ["gone1", "stays"]) {
    await run("add_install", { id, token_hash: `hash-${id}`, now: NOON });
    await watch(`${id}-moment`, id, NOON);
    await run("add_report", { id: `${id}-report`, install_id: id, made_at: NOON, limit: 3, since: 0 });
  }
  await run("delete_install", { id: "gone1" });
  // Reads the schema, so that a table somebody adds later is searched too.
  const tables = await rows<{ name: string }>("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '\\_%' ESCAPE '\\'");
  expect(tables.length).toBeGreaterThanOrEqual(7);
  for (const { name } of tables) {
    const everything = JSON.stringify(await rows(`SELECT * FROM "${name}"`));
    expect(everything, name).not.toContain("gone1");
  }
  expect(await run("moments_of", { install_id: "stays" })).toHaveLength(1);
});

test("only idle installs are forgotten", async () => {
  await rows("DELETE FROM installs");
  for (const id of ["idle", "watching", "reporting", "new"]) {
    await run("add_install", { id, token_hash: `hash-${id}`, now: id === "new" ? NOON : NOON - 1 });
  }
  await watch("w", "watching", NOON);
  await run("add_report", { id: "w", install_id: "reporting", made_at: NOON, limit: 3, since: 0 });
  expect(await run("forget_idle_installs", { made_before: NOON })).toBe(1);
  expect((await rows("SELECT id FROM installs ORDER BY id")).map((row) => row.id)).toEqual(["new", "reporting", "watching"]);
});

test("an error says what kind it is and quotes nothing", async () => {
  await run("add_install", { id: "twin1", token_hash: "same", now: NOON });
  await expect(run("add_install", { id: "twin2", token_hash: "same", now: NOON })).rejects.toThrow(
    /^Storage\("d1: a constraint failed"\)$/,
  );
  const { DB } = await api().getEnv();
  await DB.exec("ALTER TABLE states RENAME TO states_away");
  try {
    await expect(run("state", { key: "k" })).rejects.toThrow(
      /^Storage\("d1: no such table, so a migration is missing"\)$/,
    );
  } finally {
    await DB.exec("ALTER TABLE states_away RENAME TO states");
  }
});

test("every statement finds its rows through an index", async () => {
  const source = readFileSync(join(here, "src/platform/db.rs"), "utf8");
  const constants = new Map(
    [...source.matchAll(/const (\w+): &str =\s*"([^"]+)"/g)].map(([, name, text]) => [name, text]),
  );
  const statements = [...source.matchAll(/"((?:SELECT|INSERT|UPDATE|DELETE) [^"]+)"/g)].map(([, sql]) =>
    sql!.replace(/\{(\w+)\}/g, (_, name) => constants.get(name)!),
  );
  expect(statements.length).toBeGreaterThan(25);
  const tables = (await rows("SELECT name FROM sqlite_master WHERE type = 'table'")).map((row) => row.name);
  const scan = new RegExp(`^SCAN (${tables.join("|")})\\b`);
  for (const sql of statements) {
    const highest = Math.max(0, ...[...sql.matchAll(/\?(\d+)/g)].map((match) => Number(match[1])));
    const plan = await rows<{ detail: string }>(`EXPLAIN QUERY PLAN ${sql}`, ...Array(highest).fill(1));
    expect(plan.map((step) => step.detail).filter((detail) => scan.test(detail)), sql).toEqual([]);
  }
});
