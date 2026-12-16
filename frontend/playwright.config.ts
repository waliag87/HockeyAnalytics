import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { defineConfig, devices } from '@playwright/test';

/**
 * End-to-end tests run the real stack: the release `iceplot` binary serving the built
 * front end (`npm run build`) and the statistics in the PostgreSQL database named by
 * DATABASE_URL (load a season first with `iceplot ingest` or `iceplot import`). Sign in
 * with Google goes through a stand-in provider (tests/e2e/oidc-provider.ts) that the
 * server is pointed at with its test-only overrides.
 */
const PORT = Number(process.env.E2E_PORT ?? 4173);
const OIDC_PORT = Number(process.env.E2E_OIDC_PORT ?? 4179);
/**
 * The browser visits the provider as `localhost` and the app as 127.0.0.1, so they
 * are different sites with separate cookies, as Google and Iceplot are. The server
 * calls the provider directly at 127.0.0.1.
 */
const OIDC_BROWSER_URL = `http://localhost:${String(OIDC_PORT)}`;
const OIDC_SERVER_URL = `http://127.0.0.1:${String(OIDC_PORT)}`;
const CLIENT_SECRET = 'e2e-client-secret';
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
  webServer: [
    {
      command: 'node tests/e2e/oidc-provider.ts',
      url: `${OIDC_SERVER_URL}/health`,
      env: {
        OIDC_PORT: String(OIDC_PORT),
        OIDC_ISSUER: OIDC_BROWSER_URL,
        OIDC_CLIENT_SECRET: CLIENT_SECRET,
      },
      reuseExistingServer: !process.env.CI,
      timeout: 15_000,
    },
    {
      command: `${BIN} serve --addr 127.0.0.1:${String(PORT)} --static-dir dist --db ${DB} --client-attempts 1000`,
      url: `http://127.0.0.1:${String(PORT)}/api/health`,
      env: {
        ICEPLOT_GOOGLE_CLIENT_ID: 'e2e-client.apps.googleusercontent.com',
        ICEPLOT_GOOGLE_CLIENT_SECRET: CLIENT_SECRET,
        ICEPLOT_PUBLIC_URL: `http://127.0.0.1:${String(PORT)}`,
        ICEPLOT_GOOGLE_AUTH_URL: `${OIDC_BROWSER_URL}/authorize`,
        ICEPLOT_GOOGLE_TOKEN_URL: `${OIDC_SERVER_URL}/token`,
        ICEPLOT_GOOGLE_JWKS_URL: `${OIDC_SERVER_URL}/jwks`,
        ICEPLOT_GOOGLE_ISSUER: OIDC_BROWSER_URL,
      },
      reuseExistingServer: !process.env.CI,
      timeout: 30_000,
    },
  ],
});
