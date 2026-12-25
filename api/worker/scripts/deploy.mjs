// Deploys both Workers to staging: every check first, then the database, then the Workers.
//
// Another project called `sillylight` lives in the same Cloudflare account. So everything that the wrangler files name
// has to start with `sillylight-weather-`, and so does whatever their ids turn out to belong to.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { experimental_readRawConfig } from "wrangler";

const here = resolve(import.meta.dirname, "..");
/** The jobs come first: they fill the store that the API reads. */
const FILES = ["wrangler.jobs.jsonc", "wrangler.api.jsonc"];
const OURS = /^sillylight-weather-[a-z0-9-]+$/;

const any = () => undefined;
const ours = (name) => (OURS.test(name) ? undefined : "has to start with sillylight-weather-");
const databaseId = (id) =>
  /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(id) ? undefined : "is not the id of a D1 database";
const namespaceId = (id) => (/^[0-9a-f]{32}$/.test(id) ? undefined : "is not the id of a KV namespace");

/** Every setting that a wrangler file may have. One that is missing here could reach something nobody checks. */
const ALLOWED = {
  $schema: any,
  name: ours,
  main: any,
  compatibility_date: any,
  observability: any,
  env: {
    staging: {
      name: ours,
      workers_dev: any,
      preview_urls: any,
      triggers: any,
      vars: { WN3_ENABLED: any },
      d1_databases: [{ binding: any, database_name: ours, database_id: databaseId, migrations_dir: any }],
      kv_namespaces: [{ binding: any, id: namespaceId }],
      r2_buckets: [{ binding: any, bucket_name: ours }],
      queues: {
        producers: [{ binding: any, queue: ours }],
        consumers: [
          {
            queue: ours,
            dead_letter_queue: ours,
            max_batch_size: any,
            max_concurrency: any,
            max_retries: any,
            retry_delay: any,
          },
        ],
      },
      ratelimits: [{ name: any, namespace_id: any, simple: any }],
      analytics_engine_datasets: [{ binding: any, dataset: ours }],
    },
  },
};

/**
 * What is wrong with a wrangler file, one line each.
 *
 * @returns {string[]}
 */
export function problems(value, path, allowed = ALLOWED) {
  if (typeof allowed === "function") {
    const complaint = allowed(value);
    return complaint ? [`${path} ${complaint}`] : [];
  }
  if (Array.isArray(allowed) !== Array.isArray(value) || typeof value !== "object" || value === null) {
    return [`${path} has the wrong shape`];
  }
  return Object.entries(value).flatMap(([key, inner]) => {
    if (Array.isArray(allowed)) return problems(inner, `${path}[${key}]`, allowed[0]);
    if (!Object.hasOwn(allowed, key)) return [`${path}.${key} is not a setting that scripts/deploy.mjs knows`];
    return problems(inner, `${path}.${key}`, allowed[key]);
  });
}

/** An id does not say whose it is, so this compares it with the names in the account. */
export function strangers({ d1_databases = [], kv_namespaces = [] }, databases, namespaces) {
  const wrongDatabases = d1_databases.filter(
    ({ database_id, database_name }) => databases.find(({ uuid }) => uuid === database_id)?.name !== database_name,
  );
  const wrongNamespaces = kv_namespaces.filter(
    ({ id }) => !OURS.test(namespaces.find((namespace) => namespace.id === id)?.title),
  );
  return [
    ...wrongDatabases.map(({ database_name }) => `the D1 id of ${database_name} belongs to something else`),
    ...wrongNamespaces.map(({ binding }) => `the KV id of ${binding} belongs to something else`),
  ];
}

/** Whether the made-up country, its wording or its outlook is in there. They are for tests. */
export function hasMadeUpParts(wasm) {
  return ["Testland", "en-x-test"].some((text) => wasm.includes(text));
}

function insist(complaints) {
  if (complaints.length > 0) throw new Error(`nothing was deployed.\n  ${complaints.join("\n  ")}`);
}

/** `wrangler` runs it and gives back what it printed. */
export function deploy({ read, build, wasm, wrangler }) {
  const configs = FILES.map((file) => ({ file, raw: read(file) }));
  insist(configs.flatMap(({ file, raw }) => problems(raw, file)));
  // One Worker would go on showing what the other one deletes.
  const switches = new Set(configs.map(({ raw }) => raw.env.staging.vars?.WN3_ENABLED));
  insist(switches.size > 1 ? ["WN3_ENABLED is not the same in both files"] : []);

  const databases = JSON.parse(wrangler("d1", "list", "--json"));
  const namespaces = JSON.parse(wrangler("kv", "namespace", "list"));
  insist(configs.flatMap(({ raw }) => strangers(raw.env.staging, databases, namespaces)));

  build();
  insist(hasMadeUpParts(wasm()) ? ["the build has made-up test data in it, see src/parts.rs"] : []);

  wrangler("d1", "migrations", "apply", "DB", "--remote", "--env", "staging", "--config", "wrangler.api.jsonc");
  for (const { file } of configs) wrangler("deploy", "--env", "staging", "--config", file);
}

if (process.argv[1] === import.meta.filename) {
  const node = (...args) => execFileSync(process.execPath, args, { cwd: here, encoding: "utf8", stdio: ["inherit", "pipe", "inherit"] });
  try {
    deploy({
      read: (file) => experimental_readRawConfig({ config: join(here, file) }).rawConfig,
      build: () => node("scripts/build.mjs", "ship"),
      wasm: () => readFileSync(join(here, "build/ship/index_bg.wasm")),
      wrangler: (...args) => {
        const printed = node("node_modules/wrangler/bin/wrangler.js", ...args);
        if (!args.includes("list")) process.stdout.write(printed);
        return printed;
      },
    });
  } catch (error) {
    console.error(`deploy: ${error.message}`);
    process.exit(1);
  }
}
