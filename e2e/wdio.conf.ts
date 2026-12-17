import { mkdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const screenshots = path.join(root, "e2e/screenshots");

export const config: WebdriverIO.Config = {
  runner: "local",
  specs: ["./specs/**/*.e2e.ts"],
  maxInstances: 1,
  capabilities: [{ browserName: "tauri" }],
  services: [
    [
      "tauri",
      {
        // Built by `pnpm run build-app`: a debug build with the `e2e` feature and embedded UI.
        appBinaryPath: path.join(root, "target/debug/bmac-app"),
        driverProvider: "embedded",
        embeddedPort: Number(process.env.BMAC_WDIO_PORT ?? 4445),
        // The app's own environment: the service spawns it with `{ ...process.env, ...env }`, so this wins over
        // the shell. The in-memory token store keeps E2E runs away from the real macOS Keychain (debug builds only).
        env: { BMAC_TOKEN_STORE: "memory" },
      },
    ],
  ],
  framework: "mocha",
  reporters: ["spec"],
  logLevel: "warn",
  outputDir: path.join(root, "e2e/logs"),
  mochaOpts: { ui: "bdd", timeout: 60_000 },
  // WebDriver screenshots need no macOS Screen Recording permission, unlike `screencapture`.
  // Failures are always captured; BMAC_SCREENSHOTS=1 captures every test, for UI evidence.
  afterTest: async (test, _context, { passed }) => {
    if (!passed || process.env.BMAC_SCREENSHOTS === "1") {
      const name = test.title.replace(/[^a-z0-9]+/gi, "-");
      const prefix = passed ? "" : "FAILED-";
      mkdirSync(screenshots, { recursive: true });
      await browser.saveScreenshot(path.join(screenshots, `${prefix}${name}.png`));
    }
  },
};
