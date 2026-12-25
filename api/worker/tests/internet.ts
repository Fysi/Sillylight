/**
 * A fake internet for the Workers under test.
 *
 * Wrangler's harness sends a Worker's outbound `fetch()` through Node's global `fetch`, so replacing that is enough.
 * Nothing here can reach a real network: a call without a stub is refused and remembered.
 */
type Reply = (request: Request) => Response | Promise<Response>;

const stubs = new Map<string, Reply>();
let strays: string[] = [];
/** Every request, with its body, whether or not it has a stub. */
export const seen: { url: string; method: string; headers: Record<string, string>; body: string }[] = [];

/** Answers calls to `url`, compared without its query, or to a whole site if `url` has no path. The latest stub wins. */
export function stub(url: string, reply: Reply) {
  stubs.set(url, reply);
}

/** Calls nobody stubbed since the last look. */
export function strayCalls(): string[] {
  const calls = strays;
  strays = [];
  return calls;
}

globalThis.fetch = async (input, init) => {
  const request = new Request(input, init);
  const { origin, pathname } = new URL(request.url);
  const headers = Object.fromEntries(request.headers);
  seen.push({ url: request.url, method: request.method, headers, body: await request.clone().text() });
  const reply = stubs.get(origin + pathname) ?? stubs.get(origin);
  if (!reply) {
    strays.push(request.url);
    throw new TypeError("no stub for this call");
  }
  return reply(request);
};
