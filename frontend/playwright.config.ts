import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { defineConfig, devices } from '@playwright/test';

/**
 * End-to-end tests run the real stack: the release `iceplot` binary serving the built
 * front end (`npm run build`) and the statistics in the PostgreSQL database named by
 * DATABASE_URL (load a season first with `iceplot ingest` or `iceplot import`).
 */
const PORT = Number(process.env.E2E_PORT ?? 4173);
const BIN = process.env.ICEPLOT_BIN ?? '../backend/target/release/iceplot';
// A fresh accounts database per run, so tests never meet accounts from earlier runs.
const DB = process.env.E2E_DB ?? join(tmpdir(), `iceplot-e2e-${String(Date.now())}.sqlite3`);

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['github'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    trace: 'off',
  },
  projects: [
    {
      name: 'desktop',
      use: { ...devices['Desktop Chrome'], viewport: { width: 1280, height: 900 } },
    },
    { name: 'mobile', use: { ...devices['Pixel 7'] } },
  ],
  webServer: {
    command: `${BIN} serve --addr 127.0.0.1:${PORT} --static-dir dist --db ${DB} --client-attempts 1000`,
    url: `http://127.0.0.1:${PORT}/api/health`,
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
});
