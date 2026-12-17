import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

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
      },
    ],
  ],
  framework: "mocha",
  reporters: ["spec"],
  logLevel: "warn",
  outputDir: path.join(root, "e2e/logs"),
  mochaOpts: { ui: "bdd", timeout: 60_000 },
  afterTest: async (test, _context, { passed }) => {
    if (!passed) {
      const name = test.title.replace(/[^a-z0-9]+/gi, "-");
      await browser.saveScreenshot(path.join(root, `e2e/screenshots/${name}.png`));
    }
  },
};
