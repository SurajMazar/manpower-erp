import { defineConfig } from "@playwright/test";
// Needs a running API with demo data, the web server and the mail catcher. `sh scripts/e2e.sh` starts what is missing.
export default defineConfig({
  testDir: "./e2e", fullyParallel: true, workers: process.env.CI ? 2 : 4, timeout: 30_000, expect: { timeout: 8_000 }, retries: 0, reporter: [["list"]],
  outputDir: "./test-results",
  use: { baseURL: process.env.E2E_URL ?? "http://localhost:3220", trace: "retain-on-failure", screenshot: "only-on-failure", channel: process.env.CI ? undefined : "chrome", contextOptions: { reducedMotion: "reduce" }, actionTimeout: 8_000 },
  projects: [{ name: "setup", testMatch: /setup\.ts/ }, { name: "app", testMatch: /.*\.spec\.ts/, dependencies: ["setup"] }],
});
