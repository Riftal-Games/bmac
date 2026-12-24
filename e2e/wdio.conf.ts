import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import {
  createWriteStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { explainStall, requireDrawing } from "./drawing";
import { keychainState, UNREADABLE } from "./keychain";
import { requireBackground } from "./nativeKeys";
import { ignoreWindowBlur } from "./windowBlur";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

// The specs share one data folder and one mock, so each starts from what the ones before it left. versions-last deletes
// every installed version, all made up by itself, so it runs before version-import, which needs none installed and sets
// aside the versions it imports and puts the profiles file back as it found it. Both run before google-download, which
// installs the newest version that play, content, duplicate, versions and library use. content removes what it imports,
// duplicate
// removes the profiles it adds, versions removes its profiles and its made-up versions, delete-profile needs the
// sign-in and the installed version and puts the profiles file back as it found it, keyboard needs the same two (or
// signs in and downloads when run alone), deletes the profile it makes and sets aside its made-up version, apk-import
// uses the sign-in (or signs in when run alone) and sets aside the versions it imports, and library signs out. The app
// quits after window-size, which loses the in-memory sign-in, so it and window-size-relaunch run last.
const specOrder = [
  "app-version",
  "window-blur",
  "versions-last",
  "version-import",
  "google-download",
  "play",
  "content",
  "duplicate",
  "versions",
  "delete-profile",
  "keyboard",
  "apk-import",
  "library",
  "window-size",
  "window-size-relaunch",
].map((name) => `${name}.e2e.ts`);
// Recursive, so a spec in a subfolder shows up as unordered instead of never running.
const specFiles = readdirSync(path.join(root, "e2e/specs"), { recursive: true, encoding: "utf8" }).filter((file) =>
  file.endsWith(".e2e.ts"),
);
const unordered = specFiles.filter((file) => !specOrder.includes(file));
const missing = specOrder.filter((file) => !specFiles.includes(file));
if (unordered.length > 0 || missing.length > 0) {
  throw new Error(`e2e/wdio.conf.ts's spec order is out of date: add ${unordered}, drop ${missing}`);
}
const screenshots = path.join(root, "e2e/screenshots");
const logs = path.join(root, "e2e/logs");
// Built by `pnpm run build-app`, next to the app.
const mockBinary = path.join(root, "target/debug/examples/mock_google");
// The stand-in game client (T-061), built below.
const fakeGame = path.join(root, "target/debug/examples/fake_game");
// Built by `pnpm run build-app`.
const appBinary = path.join(root, "target/debug/bmac-app");
const port = Number(process.env.BMAC_WDIO_PORT ?? 4445);

// The app's environment is fixed for the whole run, and fake_game reads `FAKE_GAME_EXIT` from it. So the app's
// `BMAC_GAME_CLIENT` is a link the play spec points at fake_game itself or at this program, which starts fake_game
// with `FAKE_GAME_EXIT=1`. It must be compiled: a launch refuses a `#!` script.
const crashingGame = `use std::os::unix::process::CommandExt;

fn main() {
    let mut args = std::env::args_os();
    let mut game = std::process::Command::new(env!("FAKE_GAME"));
    if let Some(name) = args.next() {
        game.arg0(name);
    }
    let error = game.args(args).env("FAKE_GAME_EXIT", "1").exec();
    eprintln!("crashing_game: could not start fake_game: {error}");
    std::process::exit(2);
}
`;

function run(command: string, args: string[], env: NodeJS.ProcessEnv = process.env) {
  const done = spawnSync(command, args, { cwd: root, env, stdio: ["ignore", "inherit", "inherit"] });
  if (done.status !== 0) throw new Error(`${command} ${args.join(" ")} failed with ${done.status ?? done.signal}`);
}

/** Quits the app serving `port`, which must be this checkout's, and writes its pid to `record`. */
async function quitApp(port: number, record: string) {
  const output = (command: string, args: string[]) => spawnSync(command, args, { encoding: "utf8" }).stdout.trim();
  const pid = Number(output("lsof", ["-nP", "-t", `-iTCP:${port}`, "-sTCP:LISTEN"]));
  const command = output("ps", ["-o", "command=", "-p", String(pid)]);
  if (command !== appBinary) throw new Error(`port ${port} is served by "${command}", not ${appBinary}`);
  process.kill(pid, "SIGTERM");
  const deadline = Date.now() + 10_000;
  for (;;) {
    try {
      process.kill(pid, 0);
    } catch {
      break;
    }
    if (Date.now() > deadline) throw new Error(`the app, ${pid}, did not quit`);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  writeFileSync(record, String(pid));
}

/** What the started mock answers at `/__mock/<name>`. */
async function mockAnswer(name: string) {
  const response = await fetch(`${process.env.BMAC_E2E_MOCK_URL}/__mock/${name}`);
  if (!response.ok) throw new Error(`mock_google answered /__mock/${name} with ${response.status}`);
  return response.text();
}

let mock: ChildProcess | undefined;
// Each worker loads this file again with the launcher's environment, so only the launcher starts the mock and makes
// the data folder; the specs read both from these variables.
if (!process.env.BMAC_E2E_MOCK_URL) {
  if (!existsSync(mockBinary)) throw new Error(`${mockBinary} is missing: run \`pnpm -C e2e build-app\` first`);
  if (spawnSync("clang", ["--version"]).status !== 0) {
    throw new Error("clang is missing: install Apple's Command Line Tools with `xcode-select --install`");
  }
  // An unreadable item fails the spec's Keychain test, not the whole run.
  try {
    process.env.BMAC_E2E_KEYCHAIN_BEFORE = keychainState();
  } catch {
    process.env.BMAC_E2E_KEYCHAIN_BEFORE = UNREADABLE;
  }
  process.env.BMAC_E2E_DATA_DIR = realpathSync(mkdtempSync(path.join(os.tmpdir(), "bmac-e2e-")));
  run("cargo", ["build", "-p", "launcher-core", "--example", "fake_game"]);
  const clients = realpathSync(mkdtempSync(path.join(os.tmpdir(), "bmac-e2e-client-")));
  writeFileSync(path.join(clients, "crashing_game.rs"), crashingGame);
  run(
    "rustc",
    ["--edition", "2021", "-o", path.join(clients, "crashing_game"), path.join(clients, "crashing_game.rs")],
    { ...process.env, FAKE_GAME: fakeGame },
  );
  symlinkSync(fakeGame, path.join(clients, "game"));
  process.env.BMAC_E2E_FAKE_GAME = fakeGame;
  process.env.BMAC_E2E_CRASHING_GAME = path.join(clients, "crashing_game");
  process.env.BMAC_E2E_GAME_CLIENT = path.join(clients, "game");
  // Stands in for the file panel: each Import picks what this file lists, and an empty file is a cancel.
  const pick = realpathSync(mkdtempSync(path.join(os.tmpdir(), "bmac-e2e-pick-")));
  writeFileSync(path.join(pick, "files.txt"), "");
  process.env.BMAC_E2E_PICK_FILES = path.join(pick, "files.txt");
  writeFileSync(path.join(pick, "folder.txt"), "");
  process.env.BMAC_E2E_PICK_FOLDER = path.join(pick, "folder.txt");
  // A short folder name, as a socket's path may have only 103 characters.
  const keys = realpathSync(mkdtempSync(path.join(os.tmpdir(), "bmac-e2e-keys-")));
  process.env.BMAC_E2E_APP_LIBRARY = path.join(keys, "inApp.dylib");
  process.env.BMAC_E2E_KEYS_SOCKET = path.join(keys, "socket");
  run("clang", [
    ...["-dynamiclib", "-fobjc-arc", "-Wall", "-Wextra", "-Werror", "-framework", "AppKit", "-framework", "WebKit"],
    ...["-o", process.env.BMAC_E2E_APP_LIBRARY],
    ...["nativeKeys.m", "background.m"].map((file) => path.join(root, "e2e", file)),
  ]);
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
  // The launch files' sources table and hashes for the mock's fixtures, so the app fetches the newest version's
  // launch files from the mock and checks them against these instead of the real files' hashes (debug builds only).
  const launch = realpathSync(mkdtempSync(path.join(os.tmpdir(), "bmac-e2e-launch-")));
  for (const [answer, file, variable] of [
    ["launch-sources", "sources.json", "BMAC_E2E_LAUNCH_SOURCES"],
    ["launch-hashes", "hashes.txt", "BMAC_E2E_LAUNCH_HASHES"],
  ] as const) {
    writeFileSync(path.join(launch, file), await mockAnswer(answer));
    process.env[variable] = path.join(launch, file);
  }
  // The certificate the mock signs made-up APKs with, whose key is new at each start of the mock.
  process.env.BMAC_E2E_APK_SIGNER = await mockAnswer("apk-signer");
}
const mockUrl = process.env.BMAC_E2E_MOCK_URL;
const dataDir = process.env.BMAC_E2E_DATA_DIR;
const gameClient = process.env.BMAC_E2E_GAME_CLIENT;
const pickFiles = process.env.BMAC_E2E_PICK_FILES;
const pickFolder = process.env.BMAC_E2E_PICK_FOLDER;
const launchSources = process.env.BMAC_E2E_LAUNCH_SOURCES;
const launchHashes = process.env.BMAC_E2E_LAUNCH_HASHES;
const apkSigner = process.env.BMAC_E2E_APK_SIGNER;
const appLibrary = process.env.BMAC_E2E_APP_LIBRARY;
const keysSocket = process.env.BMAC_E2E_KEYS_SOCKET;
if (!mockUrl || !dataDir || !gameClient || !pickFiles || !pickFolder || !launchSources || !launchHashes || !apkSigner) {
  throw new Error("something mock_google or this config makes for a run is unknown");
}
if (!appLibrary || !keysSocket) throw new Error("the library loaded into the app, or its socket, is unknown");

export const config: WebdriverIO.Config = {
  runner: "local",
  // Single files, run in the order listed, each in its own WebDriver session, against the one app process.
  specs: specOrder.map((file) => `./specs/${file}`),
  maxInstances: 1,
  capabilities: [{ browserName: "tauri" }],
  services: [
    [
      "tauri",
      {
        // A debug build with the `e2e` feature and embedded UI.
        appBinaryPath: appBinary,
        driverProvider: "embedded",
        embeddedPort: port,
        // The app's own environment: the service spawns it with `{ ...process.env, ...env }`, so this wins over
        // the shell. The in-memory token store keeps E2E runs away from the real macOS Keychain, and the endpoint
        // overrides send every request to the local mock (debug builds only).
        env: {
          BMAC_TOKEN_STORE: "memory",
          BMAC_DATA_DIR: dataDir,
          BMAC_VERSIONDB_URL: `${mockUrl}/versiondb`,
          BMAC_GOOGLE_BASE_URL: mockUrl,
          BMAC_GOOGLE_SIGNIN_URL: `${mockUrl}/signin`,
          // Play starts the stand-in client in place of the engine (debug builds only).
          BMAC_GAME_CLIENT: gameClient,
          // Import reads the picked paths from this file and opens no panel (debug builds only).
          BMAC_PICK_FILES: pickFiles,
          // The same for a version import, which picks the one folder this file lists (debug builds only).
          BMAC_PICK_FOLDER: pickFolder,
          // An APK import takes this certificate's signature for Minecraft's own too (debug builds only).
          BMAC_TRUSTED_APK_SIGNER: apkSigner,
          // The stand-in's check also refuses missing or wrong launch files, as a real launch does (debug builds
          // only). So the play spec needs the launch files the download spec fetches.
          BMAC_STAND_IN_CHECKS_FILES: "1",
          BMAC_LAUNCH_SOURCES: launchSources,
          BMAC_LAUNCH_HASHES: launchHashes,
          // e2e/background.m keeps the app in the background, and e2e/nativeKeys.m presses a key in the app's window
          // when nativeKeys.ts asks over the socket. Only for the app: a library named for this process would load
          // into everything it starts.
          DYLD_INSERT_LIBRARIES: appLibrary,
          BMAC_E2E_KEYS_SOCKET: keysSocket,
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
  mochaOpts: {
    ui: "bdd",
    timeout: 60_000,
    // Before a spec's own hooks, which open menus too, and before each test, in case the page is a new one.
    rootHooks: {
      beforeAll: ignoreWindowBlur,
      beforeEach: [requireDrawing, ignoreWindowBlur],
      afterAll: requireBackground,
    },
  },
  // The relaunch for window-size-relaunch: after the session, which needs the app to end, and before the next spec
  // file, for which the Tauri service starts an app that no longer answers.
  afterSession: async (_config, _capabilities, specs) => {
    if (specs.some((spec) => spec.endsWith("/window-size.e2e.ts"))) {
      await quitApp(port, path.join(dataDir, "e2e-quit-pid"));
    }
  },
  onComplete: () => {
    mock?.stdin?.end();
    if (mock) {
      rmSync(dataDir, { recursive: true, force: true });
      rmSync(path.dirname(gameClient), { recursive: true, force: true });
      rmSync(path.dirname(pickFiles), { recursive: true, force: true });
      rmSync(path.dirname(launchSources), { recursive: true, force: true });
      rmSync(path.dirname(keysSocket), { recursive: true, force: true });
    }
  },
  // WebDriver screenshots need no macOS Screen Recording permission, unlike `screencapture`.
  // Failures are always captured; BMAC_SCREENSHOTS=1 captures every test, for UI evidence.
  afterTest: async (test, _context, { passed, error }) => {
    if (!passed || process.env.BMAC_SCREENSHOTS === "1") {
      const name = test.title.replace(/[^a-z0-9]+/gi, "-");
      const prefix = passed ? "" : "FAILED-";
      mkdirSync(screenshots, { recursive: true });
      await browser.saveScreenshot(path.join(screenshots, `${prefix}${name}.png`));
    }
    if (error) await explainStall(error);
  },
};
