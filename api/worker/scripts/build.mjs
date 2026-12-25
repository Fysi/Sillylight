// Builds the wasm with the worker-build that belongs to the `worker` crate.
//
//   node scripts/build.mjs ship    into build/ship, the only one that is ever deployed
//   node scripts/build.mjs test    into build/test, with the made-up country and the probe

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

const here = resolve(import.meta.dirname, "..");
const tools = join(here, ".tools");
const extra = { ship: [], test: ["--features", "made-up"] };

/** The version that api/Cargo.toml pins. Nothing else names it. */
export function pinnedVersion(cargoToml) {
  const pin = /^worker = \{ version = "=(\d+\.\d+\.\d+)"/m.exec(cargoToml);
  if (!pin) throw new Error('api/Cargo.toml must pin the worker crate exactly, such as version = "=0.9.0"');
  return pin[1];
}

/** worker-build writes the JavaScript around the wasm, so a different version makes a Worker that breaks later. */
export function checkVersion(binary, wanted) {
  const said = execFileSync(binary, ["--version"], { encoding: "utf8" }).trim();
  if (said !== wanted) {
    throw new Error(
      `${binary} is version ${said}, but api/Cargo.toml pins the worker crate to ${wanted}. ` +
        "The two must be the same version. Delete api/worker/.tools and build again.",
    );
  }
}

function workerBuild() {
  const version = pinnedVersion(readFileSync(join(here, "../Cargo.toml"), "utf8"));
  const root = join(tools, `worker-build-${version}`);
  const binary = join(root, "bin/worker-build");
  if (!existsSync(binary)) {
    const install = ["install", "worker-build", "--version", version, "--locked", "--quiet", "--root", root];
    execFileSync("cargo", install, { stdio: "inherit" });
  }
  checkVersion(binary, version);
  return binary;
}

function build(kind) {
  if (!(kind in extra)) throw new Error("usage: node scripts/build.mjs ship|test ...");
  const args = ["--release", "--out-dir", `build/${kind}`, "--locked", ...extra[kind]];
  // Its own cache, because every version of worker-build deletes the tools of the others.
  const env = { ...process.env, XDG_CACHE_HOME: join(tools, "cache") };
  execFileSync(workerBuild(), args, { cwd: here, env, stdio: "inherit" });
}

if (process.argv[1] === import.meta.filename) {
  try {
    process.argv.slice(2).forEach(build);
  } catch (error) {
    console.error(`build: ${error.message}`);
    process.exit(1);
  }
}
