import { defineConfig, devices } from '@playwright/test';

// The dashboard's happy paths, driven through a real browser.
//
// Two servers are expected, both seeded throwaway checkouts (see README.md):
//   E2E_BASE       the ordinary one — tree and ontology complete (default 8091)
//   E2E_BASE_OPEN  an ontology with a slot still open, for the answer flow (8092)
const base = process.env.E2E_BASE || 'http://localhost:8091';

export default defineConfig({
  testDir: './specs',
  timeout: 45_000,
  expect: { timeout: 10_000 },
  fullyParallel: false,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: base,
    screenshot: 'only-on-failure',
    trace: 'retain-on-failure',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
});
