import { defineConfig } from "@playwright/test"

// The e2e regression suite runs against the real gateway: `./facty serve`
// boots on :4173 and serves this SPA from web/dist (built first —
// `pnpm test:e2e`). Journeys are the top of the test pyramid (the OST
// round, 2026-12-02): one spec per journey, growing per slice.
export default defineConfig({
  testDir: "e2e",
  timeout: 30_000,
  use: {
    baseURL: "http://127.0.0.1:4173",
    permissions: ["clipboard-read", "clipboard-write"],
  },
  webServer: {
    // A dedicated, always-fresh store keeps the first-run journeys
    // deterministic: an empty factory on every run, regardless of the
    // developer machine's real cases.
    command:
      "cd .. && FACTY_STORE_DIR=/tmp/facty-e2e-store ./facty init-db && FACTY_STORE_DIR=/tmp/facty-e2e-store ./facty serve --port 4173",
    url: "http://127.0.0.1:4173/api/ops",
    reuseExistingServer: true,
    timeout: 30_000,
  },
})
