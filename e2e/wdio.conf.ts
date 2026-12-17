import { type ChildProcess, spawn } from "node:child_process";
import { createWriteStream, existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { keychainState, UNREADABLE } from "./keychain";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const screenshots = path.join(root, "e2e/screenshots");
const logs = path.join(root, "e2e/logs");
// Built by `pnpm run build-app`, next to the app.
const mockBinary = path.join(root, "target/debug/examples/mock_google");

let mock: ChildProcess | undefined;
// Each worker loads this file again with the launcher's environment, so only the launcher starts the mock and makes
// the data folder; the specs read both from these variables.
if (!process.env.BMAC_E2E_MOCK_URL) {
  if (!existsSync(mockBinary)) throw new Error(`${mockBinary} is missing: run \`pnpm -C e2e build-app\` first`);
  // An unreadable item fails the spec's Keychain test, not the whole run.
  try {
    process.env.BMAC_E2E_KEYCHAIN_BEFORE = keychainState();
  } catch {
    process.env.BMAC_E2E_KEYCHAIN_BEFORE = UNREADABLE;
  }
  process.env.BMAC_E2E_DATA_DIR = realpathSync(mkdtempSync(path.join(os.tmpdir(), "bmac-e2e-")));
  const child = spawn(mockBinary, [], { stdio: ["pipe", "pipe", "pipe"] });
  mock = child;
  mkdirSync(logs, { recursive: true });
  child.stderr.pipe(createWriteStream(path.join(logs, "mock-google.log")));
  process.env.BMAC_E2E_MOCK_URL = await new Promise<string>((resolve, reject) => {
    const timer = setTimeout(() => {
      child.kill();
      reject(new Error("mock_google printed no URL within 10 s"));
    }, 10_000);
    createInterface({ input: child.stdout }).once("line", (url) => {
      clearTimeout(timer);
      resolve(url);
    });
    child.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`mock_google exited with ${code} before printing its URL`));
    });
  });
}
const mockUrl = process.env.BMAC_E2E_MOCK_URL;
const dataDir = process.env.BMAC_E2E_DATA_DIR;
if (!mockUrl || !dataDir) throw new Error("the mock's URL or the data folder is unknown");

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
        // the shell. The in-memory token store keeps E2E runs away from the real macOS Keychain, and the endpoint
        // overrides send every request to the local mock (debug builds only).
        env: {
          BMAC_TOKEN_STORE: "memory",
          BMAC_DATA_DIR: dataDir,
          BMAC_VERSIONDB_URL: `${mockUrl}/versiondb`,
          BMAC_GOOGLE_BASE_URL: mockUrl,
          BMAC_GOOGLE_SIGNIN_URL: `${mockUrl}/signin`,
          // Only for the app, never this process: ureq then sends a request for any other host to the mock as a
          // CONNECT, which the mock refuses and records, and the spec fails on it.
          ALL_PROXY: mockUrl.replace("//localhost:", "//127.0.0.1:"),
          NO_PROXY: "localhost",
        },
      },
    ],
  ],
  framework: "mocha",
  reporters: ["spec"],
  logLevel: "warn",
  outputDir: path.join(root, "e2e/logs"),
  mochaOpts: { ui: "bdd", timeout: 60_000 },
  onComplete: () => {
    mock?.stdin?.end();
    if (mock) rmSync(dataDir, { recursive: true, force: true });
  },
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
