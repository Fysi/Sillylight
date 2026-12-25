/**
 * The build that ships, with its calls to storage counted from outside, so that no counting is in the wasm.
 *
 * Each answer names those calls in a header. The clock stands still at CLOCK, when the recordings were made, so that
 * every run measures the same answers. TypeScript does not look at this file, because the build may not exist yet when
 * types are checked.
 */
import { WorkerEntrypoint, env } from "cloudflare:workers";
import Shipped from "../build/ship/index.js";

const now = Date.parse(env.CLOCK);
globalThis.Date = class extends Date {
  constructor(...args) {
    super(...(args.length ? args : [now]));
  }
};

/** What the latest request called: names, such as `FILES.get`, and a way to call the same again. */
let calls = [];

function counted(name, binding) {
  return new Proxy(binding, {
    get(target, member) {
      const value = target[member];
      if (typeof value !== "function" || member === "constructor") return value;
      return (...args) => {
        const call = () => value.apply(target, args);
        calls.push({ name: `${name}.${member}`, call });
        return call();
      };
    },
  });
}

/** Storage does the work of the latest request once more, without any of our own code. */
async function again() {
  await Promise.all(calls.map(async ({ call }) => (await call())?.arrayBuffer?.()));
  return new Response();
}

export default class extends WorkerEntrypoint {
  async fetch(request) {
    if (new URL(request.url).pathname === "/again") return again();
    calls = [];
    const bindings = Object.entries(this.env).map(([name, it]) => [name, typeof it === "object" ? counted(name, it) : it]);
    const response = await new Shipped(this.ctx, Object.fromEntries(bindings)).fetch(request);
    const answer = new Response(response.body, response);
    answer.headers.set("x-calls", calls.map(({ name }) => name).join());
    return answer;
  }

  queue(batch) {
    return new Shipped(this.ctx, this.env).queue(batch);
  }
}
