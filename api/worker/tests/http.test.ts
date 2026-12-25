/**
 * The HTTP client against a real server on this machine. Wrangler's harness passes requests through Node, which turns
 * broken connections into tidy answers, so workerd runs on its own here and opens the connections itself.
 */
import { readFileSync } from "node:fs";
import { createServer, type Socket } from "node:net";
import type { AddressInfo } from "node:net";
import { join } from "node:path";
import { gzipSync } from "node:zlib";
import { convertV4MiniflareOptions, Miniflare } from "miniflare";
import { afterAll, beforeAll, expect, test } from "vitest";
import { here, type Outcome } from "./harness";

const built = (file: string) => readFileSync(join(here, "build/test", file));
const worker = new Miniflare(
  convertV4MiniflareOptions({
    modules: [
      { type: "ESModule", path: "index.js", contents: built("index.js").toString() },
      { type: "CompiledWasm", path: "index_bg.wasm", contents: new Uint8Array(built("index_bg.wasm")) },
    ],
    compatibilityDate: "2026-12-17",
    cf: false,
  }),
);

/** Writes raw bytes to whoever asks for this path. */
const answers = new Map<string, (socket: Socket, request: string) => void>();
const closed = new Set<string>();
const requests: string[] = [];
const server = createServer((socket) => {
  let request = "";
  let path = "";
  socket.on("data", (data) => {
    request += data;
    const [head, body] = request.split("\r\n\r\n");
    const length = Number(/content-length: (\d+)/i.exec(head!)?.[1] ?? 0);
    if (body === undefined || body.length < length) return;
    path = head!.split(" ")[1]!;
    requests.push(request);
    request = "";
    answers.get(path)!(socket, head!);
  });
  socket.on("close", () => closed.add(path));
  socket.on("error", () => {});
});

let origin = "";
beforeAll(async () => {
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
});
afterAll(async () => {
  await worker.dispose();
  server.close();
});

async function ask(op: "http" | "stream", path: string, fields = {}) {
  const url = path.startsWith("/") ? origin + path : path;
  const request = { op, url, timeout_ms: 5_000, max_bytes: 1_000, ...fields };
  const response = await worker.dispatchFetch("http://worker/probe", { method: "POST", body: JSON.stringify([request]) });
  const [outcome] = (await response.json()) as Outcome[];
  if (outcome!.error !== undefined) throw new Error(outcome!.error);
  return outcome!.ok;
}

/** Says `head` and `body`, then leaves the connection as it is, closes it, or breaks it off. */
function answer(path: string, head: string[], body: string | Buffer, then: "wait" | "close" | "reset" = "wait") {
  answers.set(path, (socket) => {
    socket.write([...head, "", ""].join("\r\n"));
    socket.write(body);
    if (then === "close") socket.end();
    if (then === "reset") setTimeout(() => socket.resetAndDestroy(), 50);
  });
}

const OK = "HTTP/1.1 200 OK";
const both = ["http", "stream"] as const;

test("a request carries its headers and range, and any status is an answer", async () => {
  answer("/part?q=1", ["HTTP/1.1 206 Partial Content", "X-Upper: Yes", "Content-Range: bytes 10-13/99", "Content-Length: 4"], "part");
  const reply = await ask("http", "/part?q=1", { range: [10, 14] });
  expect([reply.status, reply.body.text]).toEqual([206, "part"]);
  expect(Object.fromEntries(reply.headers)).toMatchObject({ "x-upper": "Yes", "content-range": "bytes 10-13/99" });
  expect(requests.at(-1)).toMatch(/^GET \/part\?q=1 HTTP\/1.1\r\n/);
  expect(requests.at(-1)!.toLowerCase()).toContain("\r\nrange: bytes=10-13\r\n");
  expect(requests.at(-1)!.toLowerCase()).toContain("\r\nx-test: yes\r\n");

  answer("/limited", ["HTTP/1.1 429 Too Many Requests", "Retry-After: 30", "Content-Length: 4"], "slow");
  const limited = await ask("http", "/limited");
  expect([limited.status, Object.fromEntries(limited.headers)["retry-after"]]).toEqual([429, "30"]);
  answer("/nothing", ["HTTP/1.1 204 No Content"], "");
  expect(await ask("http", "/nothing")).toMatchObject({ status: 204, body: { size: 0 } });
});

test("a POST carries its JSON", async () => {
  answer("/post", [OK, "Content-Length: 2"], "{}");
  expect((await ask("http", "/post", { post: '{"postcodes":[]}' })).body.text).toBe("{}");
  expect(requests.at(-1)).toMatch(/^POST \/post HTTP\/1.1\r\n/);
  expect(requests.at(-1)!.toLowerCase()).toContain("\r\ncontent-type: application/json\r\n");
  expect(requests.at(-1)).toMatch(/\r\n\r\n\{"postcodes":\[\]\}$/);
});

test("a redirect is an answer and is not followed", async () => {
  answer("/moved", ["HTTP/1.1 302 Found", `Location: ${origin}/target`, "Content-Length: 0"], "");
  expect((await ask("http", "/moved")).status).toBe(302);
  expect(requests.some((request) => request.includes("/target"))).toBe(false);
});

test("a server that cannot be reached is a network fault, and so is a bad address", async () => {
  // Port 1 is reserved and nothing listens on it.
  await expect(ask("http", "http://127.0.0.1:1/")).rejects.toThrow("fault: Network");
  await expect(ask("http", "no address")).rejects.toThrow("fault: Network");
  answers.set("/hangs-up", (socket) => socket.destroy());
  await expect(ask("http", "/hangs-up")).rejects.toThrow("fault: Network");
});

test("a body that is cut off is an error, never a short answer", async () => {
  answer("/short", [OK, "Content-Length: 100"], "seven b", "close");
  answer("/reset", [OK, "Content-Length: 100"], "seven b", "reset");
  answer("/chunked", [OK, "Transfer-Encoding: chunked"], "7\r\nseven b\r\n", "close");
  answer("/mid-chunk", [OK, "Transfer-Encoding: chunked"], "64\r\nseven b", "reset");
  for (const path of ["/short", "/reset", "/chunked", "/mid-chunk"]) {
    for (const op of both) await expect(ask(op, path), `${op} ${path}`).rejects.toThrow("fault: Network");
  }
});

test("a body that is too large is refused, whether or not it says so", async () => {
  answer("/honest", [OK, "Content-Length: 1001"], "x");
  for (const op of both) await expect(ask(op, "/honest"), op).rejects.toThrow("fault: TooLarge");
  // Without a length, and without an end: only counting while it arrives can stop this one.
  answer("/endless", [OK, "Transfer-Encoding: chunked"], `1f4\r\n${"x".repeat(500)}\r\n`.repeat(3));
  for (const op of both) await expect(ask(op, "/endless"), op).rejects.toThrow("fault: TooLarge");
  await expect.poll(() => closed.has("/endless") && closed.has("/honest")).toBe(true);

  answer("/exact", [OK, "Content-Length: 1000"], "x".repeat(1_000));
  expect((await ask("http", "/exact")).body.size).toBe(1_000);
  expect(await ask("stream", "/exact")).toMatchObject({ status: 200, size: 1_000 });
});

test("a compressed body is unpacked, and the limit counts what comes out", async () => {
  const packed = (size: number) => gzipSync("x".repeat(size));
  const head = (body: Buffer) => [OK, "Content-Encoding: gzip", `Content-Length: ${body.length}`];
  answer("/packed", head(packed(900)), packed(900));
  expect((await ask("http", "/packed")).body.size).toBe(900);
  answer("/bomb", head(packed(100_000)), packed(100_000));
  await expect(ask("http", "/bomb")).rejects.toThrow("fault: TooLarge");
  // The length says nothing about the unpacked bytes, so only the packing itself can show that some are missing.
  answer("/packed-cut", head(packed(900)), packed(900).subarray(0, 15), "close");
  answer("/packed-short", [OK, "Content-Encoding: gzip", "Content-Length: 15"], packed(900).subarray(0, 15));
  answer("/packed-chunk", [OK, "Content-Encoding: gzip", "Transfer-Encoding: chunked"], Buffer.concat([Buffer.from("f\r\n"), packed(900).subarray(0, 15), Buffer.from("\r\n0\r\n\r\n")]));
  for (const path of ["/packed-cut", "/packed-short", "/packed-chunk"]) {
    for (const op of both) await expect(ask(op, path), `${op} ${path}`).rejects.toThrow("fault: Network");
  }
});

test("one deadline covers the headers and the whole body", async () => {
  answers.set("/silent", () => {});
  answer("/stalls", [OK, "Content-Length: 100"], "a bit");
  answers.set("/trickles", (socket) => {
    socket.write(`${OK}\r\nContent-Length: 900\r\n\r\n`);
    const timer = setInterval(() => socket.write("x"), 50);
    socket.on("close", () => clearInterval(timer));
  });
  for (const path of ["/silent", "/stalls", "/trickles"]) {
    for (const op of both) {
      const started = Date.now();
      await expect(ask(op, path, { timeout_ms: 400 }), `${op} ${path}`).rejects.toThrow("fault: Timeout");
      expect(Date.now() - started).toBeLessThan(3_000);
    }
  }
});

test("leaving a stream halfway closes the connection", async () => {
  answer("/long", [OK, "Transfer-Encoding: chunked"], "3\r\none\r\n");
  expect(await ask("stream", "/long", { stop_after: 1 })).toEqual({ status: 200, size: 3, chunks: 1 });
  await expect.poll(() => closed.has("/long")).toBe(true);
});
