import { spawnSync } from "node:child_process";
import { existsSync, renameSync, rmSync, symlinkSync } from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { expectHeaderFits } from "../header";

// Set by wdio.conf.ts, which starts the mock, makes the data folder and builds the stand-in game client.
const mockUrl = process.env.BMAC_E2E_MOCK_URL ?? "";
const dataDir = process.env.BMAC_E2E_DATA_DIR ?? "";
const gameClient = process.env.BMAC_E2E_GAME_CLIENT ?? "";
const fakeGame = process.env.BMAC_E2E_FAKE_GAME ?? "";
const crashingGame = process.env.BMAC_E2E_CRASHING_GAME ?? "";

const LOADED = "Loaded Minecraft library";
const GL = "[GL] Version: OpenGL ES 3.1 (stand-in)";
const CRASHED = "The game closed unexpectedly";

type MockState = { requests: string[]; foreign: string[]; accept_tos: number; newest: string };

async function mockState(): Promise<MockState> {
  const response = await fetch(`${mockUrl}/__mock/state`);
  return (await response.json()) as MockState;
}

const library = () => $('nav[aria-label="Library"]');
const mainAction = () => $("main button[data-main-action]");
const versionTrigger = () => $('main [role="combobox"]');
const details = () => $("main").$("button=Details");
const gameLog = () => $('main [role="log"]');
const runningRecord = () => path.join(dataDir, "game-running.json");

/** Points the app's game client at `target`. A rename, so a launch never finds the link missing. */
function useClient(target: string) {
  const next = `${gameClient}.next`;
  rmSync(next, { force: true });
  symlinkSync(target, next);
  renameSync(next, gameClient);
}

function pids(args: string[]): number[] {
  const found = spawnSync("pgrep", args, { encoding: "utf8" });
  return found.stdout.split("\n").filter(Boolean).map(Number);
}

/**
 * Processes started for this run's data folder, whose path every launch passes in its arguments. Other runs and the
 * real game are left out, as they use other folders. A launch sets argv[0] to the game bundle's executable, so on
 * macOS `pgrep fake_game` doesn't find the stand-in: its process name is the bundle's.
 */
const thisRunsProcesses = () => pids(["-f", "--", dataDir]);

/** The program `pid` runs, which argv[0] doesn't change: the first `txt` file lsof lists. */
function executable(pid: number): string {
  const listed = spawnSync("lsof", ["-a", "-p", String(pid), "-d", "txt", "-Fn"], { encoding: "utf8" });
  return (
    listed.stdout
      .split("\n")
      .find((line) => line.startsWith("n"))
      ?.slice(1) ?? ""
  );
}

/** The main action's label and, when it is greyed, the reason it gives. */
async function actionNow(): Promise<string> {
  return browser.execute(() => {
    const button = document.querySelector("main button[data-main-action]");
    if (!button) return "no main action";
    const reason = button.getAttribute("aria-describedby");
    const off = button.getAttribute("aria-disabled") === "true";
    const why = reason ? document.getElementById(reason)?.textContent : null;
    return `${button.textContent}${off ? " (off)" : ""}${why ? `: ${why}` : ""}`;
  });
}

/** Waits until the main action reads `label`, enabled. */
async function waitForAction(label: string, timeout = 30_000) {
  try {
    await browser.waitUntil(
      async () =>
        (await mainAction().getText()) === label && (await mainAction().getAttribute("aria-disabled")) === null,
      { timeout },
    );
  } catch {
    throw new Error(`the main action never became an enabled ${label}; it shows ${await actionNow()}`);
  }
}

// Waits for the open log to finish growing in, so a screenshot shows it settled: fully opaque, and as tall as it
// was a moment ago.
async function logSettled() {
  let last = -1;
  await browser.waitUntil(async () => {
    const height = await browser.execute(() => {
      const region = document.querySelector('main [role="log"]');
      if (!region) return -1;
      for (let node: Element | null = region; node; node = node.parentElement) {
        if (getComputedStyle(node).opacity !== "1") return -1;
      }
      return region.parentElement!.getBoundingClientRect().height;
    });
    const steady = height > 0 && height === last;
    last = height;
    return steady;
  }, { interval: 150, timeout: 15_000, timeoutMsg: "the open game log never settled" });
}

// Radix opens the list on pointerdown and picks an option on pointerup. Where a WebDriver click doesn't, the keyboard
// does.
async function chooseVersion(version: string) {
  const list = $('[role="listbox"]');
  await versionTrigger().click();
  if (!(await list.isDisplayed())) {
    await browser.execute(() => document.querySelector<HTMLElement>('main [role="combobox"]')?.focus());
    await browser.keys("Enter");
  }
  await list.waitForDisplayed({ timeout: 5_000 });
  const option = list.$(`[role="option"]*=${version}`);
  await option.waitForDisplayed({ timeout: 20_000 });
  await option.click();
  if (await list.isDisplayed()) {
    await browser.execute((element) => (element as unknown as HTMLElement).focus(), option);
    await browser.keys("Enter");
  }
  await list.waitForDisplayed({ reverse: true, timeout: 5_000 });
  await expect(versionTrigger()).toHaveAttribute("aria-label", `Version ${version}`, { wait: 10_000 });
}

/**
 * Signs in through the mock's page when the account is signed out: alone, or after a spec that signs out. Terms not
 * accepted yet are accepted, so the download that follows can run.
 */
async function signInIfNeeded() {
  const signIn = $('[data-testid="account-slot"]').$("button=Sign in");
  const account = $('button[aria-label="Account"]');
  await browser.waitUntil(async () => (await account.isDisplayed()) || (await signIn.isDisplayed()), {
    timeout: 20_000,
    timeoutMsg: "neither the account menu nor Sign in showed",
  });
  if (await account.isDisplayed()) return;
  const main = await browser.getWindowHandle();
  await signIn.click();
  // The sign-in window closes itself; once only the app's window is left, the driver goes back to it.
  await browser.waitUntil(
    async () => {
      try {
        if ((await browser.getWindowHandles()).length !== 1) return false;
        await browser.switchToWindow(main);
        return await account.isDisplayed();
      } catch {
        return false;
      }
    },
    { timeout: 30_000, timeoutMsg: "the main window never showed the account menu" },
  );
  if ((await mockState()).accept_tos > 0) return;
  const dialog = $('[role="dialog"]');
  await dialog.waitForDisplayed({ timeout: 30_000 });
  await dialog.$("button=Accept").click();
  await dialog.waitForDisplayed({ reverse: true, timeout: 30_000 });
}

describe("Play, the game log and Stop with the stand-in client", () => {
  before(async () => {
    expect(mockUrl).toMatch(/^http:\/\/localhost:\d+$/);
    for (const value of [dataDir, gameClient, fakeGame, crashingGame]) expect(value).not.toBe("");
    useClient(fakeGame);
    expect(thisRunsProcesses()).toEqual([]);

    const first = library().$('[role="group"] button');
    await first.waitForClickable({ timeout: 20_000 });
    await first.click();
    await expect(first).toHaveAttribute("aria-current", "page");
    await signInIfNeeded();
  });

  after(() => {
    useClient(fakeGame);
    // A game a failed test left running would outlive the run.
    for (const pid of thisRunsProcesses()) {
      try {
        process.kill(pid, "SIGKILL");
      } catch (error) {
        // Already gone between the lookup and the kill.
        if ((error as NodeJS.ErrnoException).code !== "ESRCH") throw error;
      }
    }
  });

  // After google-download.e2e.ts the newest version is installed. Alone, this spec signs in and downloads it from the
  // header, which with the 40 s wait for Play can outlast mocha's 60 s.
  it("shows Play for the installed newest version", async function () {
    this.timeout(120_000);
    const { newest } = await mockState();
    await chooseVersion(newest);
    if (!existsSync(path.join(dataDir, "versions", newest))) {
      await waitForAction("Download");
      await mainAction().click();
    }
    await waitForAction("Play", 40_000);
    // Play stays on once the game check has answered.
    await browser.pause(3_000);
    await waitForAction("Play", 1_000);
    expect(existsSync(runningRecord())).toBe(false);
    await expect(details()).not.toBeExisting();
  });

  it("starts the game: Play becomes Stop and the sidebar says Playing", async () => {
    const { newest } = await mockState();
    await mainAction().click();
    await waitForAction("Stop");
    await expect(library()).toHaveText(expect.stringContaining(`${newest} · Playing`), { wait: 10_000 });
    const games = thisRunsProcesses();
    expect(games).toHaveLength(1);
    expect(executable(games[0])).toBe(fakeGame);
    expect(existsSync(runningRecord())).toBe(true);
    await expectHeaderFits("playing", ["name", "options", "picker", "action", "line", "tabs"]);
  });

  // Both of the stand-in's first lines are in the log before Stop, so the log checked here is complete.
  it("shows the stand-in's log behind Details while the game runs", async () => {
    await expect(details()).toHaveAttribute("aria-expanded", "false");
    await expect(gameLog()).not.toBeExisting();
    await details().click();
    await expect(details()).toHaveAttribute("aria-expanded", "true");
    await expect(gameLog()).toHaveText(expect.stringContaining(LOADED), { wait: 15_000 });
    await expect(gameLog()).toHaveText(expect.stringContaining(GL), { wait: 15_000 });
    await expect(mainAction()).toHaveText("Stop");
    await logSettled();
  });

  it("stops the game: Stop brings Play back and leaves nothing running", async () => {
    const { newest } = await mockState();
    await mainAction().click();
    await waitForAction("Play");
    await browser.waitUntil(() => thisRunsProcesses().length === 0, {
      timeout: 10_000,
      timeoutMsg: "a process of this run was still running after Stop",
    });
    expect(existsSync(runningRecord())).toBe(false);
    await expect(library()).not.toHaveText(expect.stringContaining(`${newest} · Playing`));
    // bmac ended it, so no line says how it ended.
    await expect($("main")).not.toHaveText(expect.stringContaining(CRASHED));
    // The log stays until the next Play.
    await expect(gameLog()).toHaveText(expect.stringContaining(LOADED));
  });

  it("shows the crash line when the game exits with code 1", async () => {
    useClient(crashingGame);
    await mainAction().click();
    const line = $("main").$(`[role="alert"]*=${CRASHED}`);
    await line.waitForDisplayed({ timeout: 30_000 });
    await waitForAction("Play");
    // The next Play closes the previous game's Details.
    await expect(details()).toHaveAttribute("aria-expanded", "false");
    await expectHeaderFits("the crash line", ["name", "options", "picker", "action", "line", "tabs"]);
  });

  it("opens the crashed game's log from Details on the crash line", async () => {
    await details().click();
    await expect(details()).toHaveAttribute("aria-expanded", "true");
    await expect(gameLog()).toHaveText(expect.stringContaining(LOADED), { wait: 15_000 });
    await expect(gameLog()).toHaveText(expect.stringContaining(GL));
    await expect($("main").$(`[role="alert"]*=${CRASHED}`)).toBeDisplayed();
    await logSettled();
  });

  it("leaves no game running and no running record after the crash", async () => {
    await browser.waitUntil(() => thisRunsProcesses().length === 0, {
      timeout: 10_000,
      timeoutMsg: "a process of this run was still running after the crash",
    });
    expect(existsSync(runningRecord())).toBe(false);
  });

  it("sent nothing to another host", async () => {
    const state = await mockState();
    expect(state.foreign).toEqual([]);
    const resources = await browser.execute(() =>
      performance.getEntriesByType("resource").map((entry) => entry.name),
    );
    expect(resources.filter((name) => /^https?:/i.test(name) && !name.startsWith(`${mockUrl}/`))).toEqual([]);
  });
});
