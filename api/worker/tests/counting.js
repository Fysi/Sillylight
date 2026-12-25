/**
 * The build that ships, with its calls to storage counted from outside, so that no counting is in the wasm.
 *
 * Each answer says in a header what it used. The clock stands still at CLOCK, when the recordings were made, so
 * that every run measures the same answers. This is plain JavaScript because the build may not exist when the types
 * are checked.
 */
import { WorkerEntrypoint, env } from "cloudflare:workers";
import Shipped from "../build/ship/index.js";

const now = Date.parse(env.CLOCK);
globalThis.Date = class extends Date {
  constructor(...args) {
    super(...(args.length ? args : [now]));
  }
};

/** A binding that adds each call to `calls`, such as `FILES.get`. */
function counted(name, binding, calls) {
  return new Proxy(binding, {
    get(target, member) {
      const value = target[member];
      if (typeof value !== "function" || member === "constructor") return value;
      return (...args) => {
        calls.push(`${name}.${member}`);
        return value.apply(target, args);
      };
    },
  });
}

export default class extends WorkerEntrypoint {
  async fetch(request) {
    const calls = [];
    const bindings = Object.entries(this.env).map(([name, binding]) => [
      name,
      typeof binding === "object" ? counted(name, binding, calls) : binding,
    ]);
    const response = await new Shipped(this.ctx, Object.fromEntries(bindings)).fetch(request);
    const answer = new Response(response.body, response);
    answer.headers.set("x-calls", calls.join());
    return answer;
  }

  queue(batch) {
    return new Shipped(this.ctx, this.env).queue(batch);
  }
}
