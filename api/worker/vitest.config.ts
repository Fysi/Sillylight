import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["tests/**/*.test.ts"],
    // Each file starts its own workerd.
    fileParallelism: false,
    // Miniflare otherwise fetches sample request metadata from the internet.
    env: { CLOUDFLARE_CF_FETCH_ENABLED: "false" },
    testTimeout: 30_000,
    hookTimeout: 60_000,
  },
});
