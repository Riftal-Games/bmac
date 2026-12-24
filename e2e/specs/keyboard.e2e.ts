import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, renameSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { press, type, type Key } from "../nativeKeys";
import { dialog, makeVersion, reloadToSettings, requireTemporaryData, setAsideMadeVersions } from "../versions";
import { reloadPage } from "../windowBlur";
import { dataDir, profilesText, selectProfile, sheet, storedProfile, type StoredProfile } from "../windowSize";

// Goes through the main flow with key presses alone, and names the control that must have the focus after each one.
// It starts from the sign-in and the installed version that google-download.e2e.ts leaves, or gets both when alone.
const mockUrl = process.env.BMAC_E2E_MOCK_URL ?? "";
const gameClient = process.env.BMAC_E2E_GAME_CLIENT ?? "";
const fakeGame = process.env.BMAC_E2E_FAKE_GAME ?? "";

const NAME = "made by keys";
const RENAMED = "renamed by keys";
const WORLD = "E2E Keyboard World";
// Older than the version the game runs, so it comes after it in the list and no new profile starts with it.
const OTHER = "0.0.7.01";

/** What the keys move through, each control as its role and name. */
const STOP = {
  profile: (name: string) => `button ${name}`,
  newProfile: "button New profile",
  settings: "button Settings",
  account: "button Account",
  options: "button Profile options",
  picker: (version: string) => `combobox Version ${version}`,
  play: "button Play",
  stop: "button Stop",
  details: "button Details",
  worlds: "tab Worlds",
  import: "button Import",
  world: `button More actions for ${WORLD}`,
  name: "textbox Name",
  cancel: "button Cancel",
  create: "button Create",
  rename: "button Rename",
  confirmDelete: "button Delete",
  option: (version: string) => `option ${version}`,
  menuRename: "menuitem Rename",
  menuWindowSize: "menuitem Window size",
  menuDuplicate: "menuitem Duplicate",
  menuDelete: "menuitem Delete",
};

/** Where focus goes by itself when something opens, closes or goes away. */
const LANDS = {
  newProfileOpened: STOP.name,
  profileCreated: STOP.profile(NAME),
  versionsOpened: (version: string) => STOP.option(version),
  versionChosen: (version: string) => STOP.picker(version),
  gameStarted: STOP.stop,
  gameStopped: STOP.play,
  optionsOpened: STOP.menuRename,
  renameOpened: STOP.name,
  renamed: STOP.options,
  worldMenuOpened: STOP.menuDelete,
  confirmationOpened: STOP.cancel,
  lastWorldDeleted: STOP.worlds,
  settingsOpened: STOP.settings,
  profileDeleted: STOP.profile("Default"),
};

type Store = { schema: number; next_id: number; profiles: StoredProfile[] };
const store = () => JSON.parse(profilesText()) as Store;
const storedNames = () => store().profiles.map((profile) => profile.name);

type MockState = { foreign: string[]; accept_tos: number; newest: string };

async function mockState(): Promise<MockState> {
  const response = await fetch(`${mockUrl}/__mock/state`);
  return (await response.json()) as MockState;
}

/** The focused element as its role and its accessible name, with a note when the page draws no focus ring for it. */
const focused = () =>
  browser.execute(() => {
    const element = document.activeElement;
    if (!element || element === document.body) return "nothing";
    const implied: Record<string, string> = { BUTTON: "button", INPUT: "textbox", H1: "heading" };
    const ids = element.getAttribute("aria-labelledby");
    const name =
      element.getAttribute("aria-label") ??
      (ids
        ? ids
            .split(" ")
            .map((id) => document.getElementById(id)?.textContent)
            .join(" ")
        : ((element as HTMLInputElement).labels?.[0] ?? element).textContent);
    const ring = element.matches(":focus-visible") ? "" : " (not :focus-visible)";
    return `${element.getAttribute("role") ?? implied[element.tagName] ?? element.tagName} ${name}${ring}`;
  });

async function expectFocus(wanted: string, after: string) {
  let last = "";
  await browser
    .waitUntil(async () => (last = await focused()) === wanted, { timeout: 15_000, interval: 50 })
    .catch((error: Error & { code?: string }) => {
      if (error.code !== "WAIT_UNTIL_TIMEOUT") throw error;
    });
  if (last !== wanted) throw new Error(`after ${after} the focus is on "${last}", not on "${wanted}"`);
}

/** Presses `key` once and checks which control has the focus then. */
async function step(key: Key, wanted: string) {
  const from = await focused();
  await press(key);
  await expectFocus(wanted, `${key} on "${from}"`);
}

/** Presses `key` once for each of `stops`, which must take the focus in that order. */
async function walk(key: Key, stops: string[]) {
  for (const stop of stops) await step(key, stop);
}

/** Presses `key` until `wanted` has the focus. For the setup only, as it passes over whatever is in between. */
async function seek(key: Key, wanted: string) {
  const passed: string[] = [];
  for (let presses = 0; presses < 40; presses += 1) {
    const now = await focused();
    if (now === wanted) return;
    passed.push(now);
    await press(key);
    await browser.pause(100);
  }
  throw new Error(`${key} never reached "${wanted}", only ${passed.join(", ")}`);
}

const mainAction = () => $("main button[data-main-action]");

async function waitForAction(label: string, timeout = 30_000) {
  await browser.waitUntil(
    () =>
      browser.execute((wanted) => {
        const button = document.querySelector("main button[data-main-action]");
        return button?.textContent === wanted && !button.hasAttribute("aria-disabled");
      }, label),
    { timeout, timeoutMsg: `the main action never became an enabled ${label}` },
  );
}

const thisRunsGames = () =>
  spawnSync("pgrep", ["-f", "--", dataDir], { encoding: "utf8" }).stdout.split("\n").filter(Boolean).map(Number);

const worldFolder = (profile: string) =>
  path.join(dataDir, "profile-data", storedProfile(profile).id, "games/com.mojang/minecraftWorlds/e2e-keyboard");

/** Signs in through the mock's page and accepts its terms, unless a spec before this one did. */
async function signInIfNeeded() {
  const signIn = $('[data-testid="account-slot"]').$("button=Sign in");
  const account = $('button[aria-label="Account"]');
  await browser.waitUntil(async () => (await account.isDisplayed()) || (await signIn.isDisplayed()), {
    timeout: 20_000,
    timeoutMsg: "neither the account menu nor Sign in showed",
  });
  if (await account.isDisplayed()) return;
  const main = await browser.getWindowHandle();
  await seek("Tab", "button Sign in");
  await press("Enter");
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
  await sheet().$("button=Accept").waitForEnabled({ timeout: 30_000 });
  await seek("Tab", "button Accept");
  await press("Enter");
  await sheet().waitForDisplayed({ reverse: true, timeout: 30_000 });
}

/** Downloads the newest version for the selected profile, unless a spec before this one did. */
async function installIfNeeded(newest: string) {
  if (existsSync(path.join(dataDir, "versions", newest))) return;
  const picker = await $('main [role="combobox"]').getAttribute("aria-label");
  if (picker !== `Version ${newest}`) {
    await seek("Tab", `combobox ${picker}`);
    await press("Enter");
    await $(`[role="option"]*=${newest}`).waitForDisplayed({ timeout: 20_000 });
    await seek("ArrowDown", `option ${newest}`);
    await press("Enter");
  }
  await waitForAction("Download");
  await seek("Tab", "button Download");
  await press("Enter");
  await waitForAction("Play", 60_000);
}

describe("The main flow with the keyboard only", () => {
  let found: Store | null = null;
  let newest = "";
  // Each test starts where the one before it left the focus, so after a failure the rest would only repeat it.
  let failed = false;

  beforeEach(function () {
    if (failed) this.skip();
  });

  afterEach(function () {
    failed ||= this.currentTest?.state === "failed";
  });

  before(async function () {
    this.timeout(180_000);
    for (const value of [mockUrl, dataDir, gameClient, fakeGame]) expect(value).not.toBe("");
    requireTemporaryData();
    const next = `${gameClient}.next`;
    rmSync(next, { force: true });
    symlinkSync(fakeGame, next);
    renameSync(next, gameClient);
    expect(thisRunsGames()).toEqual([]);
    newest = (await mockState()).newest;

    await reloadPage();
    await signInIfNeeded();
    await installIfNeeded(newest);
    found = store();
    expect(storedNames()).toEqual(["Default"]);
    makeVersion(OTHER);
    // A new page lists the made-up version too, and its first Tab starts from its top.
    await reloadPage();
    await waitForAction("Play");
    expect(await focused()).toBe("nothing");
  });

  after(async () => {
    for (const pid of thisRunsGames()) {
      try {
        process.kill(pid, "SIGKILL");
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== "ESRCH") throw error;
      }
    }
    // After a failure the profile is still there. `next_id` stays, so that no id is given twice.
    if (found && storedNames().length > found.profiles.length) {
      writeFileSync(path.join(dataDir, "profiles.json"), JSON.stringify({ ...found, next_id: store().next_id }));
    }
    setAsideMadeVersions();
    await reloadToSettings();
    await selectProfile("Default");
  });

  it("keyboard: makes a profile", async () => {
    await walk("Tab", [STOP.profile("Default"), STOP.newProfile]);
    await step("Enter", LANDS.newProfileOpened);
    await type(NAME);
    await expect(sheet().$("input")).toHaveValue(NAME);
    await expectFocus(STOP.name, "typing the name");
    await walk("Tab", [STOP.picker(newest), STOP.cancel, STOP.create]);
    await step("Enter", LANDS.profileCreated);
    await expect(sheet()).not.toBeExisting();
    await expect($("main h1")).toHaveText(NAME);
    expect(storedNames()).toEqual(["Default", NAME]);
    // The list of worlds is read again when the game ends, and shows this one then.
    mkdirSync(worldFolder(NAME), { recursive: true });
    writeFileSync(path.join(worldFolder(NAME), "levelname.txt"), WORLD);
    writeFileSync(path.join(worldFolder(NAME), "level.dat"), "made-up level");
  });

  it("keyboard: chooses its version", async () => {
    await walk("Tab", [STOP.newProfile, STOP.settings, STOP.account, STOP.options, STOP.picker(newest)]);
    await step("Enter", LANDS.versionsOpened(newest));
    await step("ArrowDown", STOP.option(OTHER));
    await step("Enter", LANDS.versionChosen(OTHER));
    await browser.waitUntil(() => storedProfile(NAME).version === OTHER, { timeoutMsg: `${OTHER} was never stored` });
    await step("Space", LANDS.versionsOpened(OTHER));
    await step("ArrowUp", STOP.option(newest));
    await step("Enter", LANDS.versionChosen(newest));
    await browser.waitUntil(() => storedProfile(NAME).version === newest, { timeoutMsg: `${newest} was never stored` });
  });

  it("keyboard: plays and stops the game", async () => {
    await waitForAction("Play");
    await step("Tab", STOP.play);
    await step("Enter", LANDS.gameStarted);
    await waitForAction("Stop");
    await browser.waitUntil(() => thisRunsGames().length === 1, { timeoutMsg: "no game was running after Play" });
    await step("Space", LANDS.gameStopped);
    await waitForAction("Play");
    await browser.waitUntil(() => thisRunsGames().length === 0, {
      timeout: 10_000,
      timeoutMsg: "the game was still running after Stop",
    });
    await expect(mainAction()).toBeFocused();
  });

  it("keyboard: renames the profile", async () => {
    await walk("Shift+Tab", [STOP.picker(newest), STOP.options]);
    await step("Enter", LANDS.optionsOpened);
    await step("Enter", LANDS.renameOpened);
    // The old name is selected, so typing takes its place.
    await type(RENAMED);
    await expect(sheet().$("input")).toHaveValue(RENAMED);
    await walk("Tab", [STOP.cancel, STOP.rename]);
    await step("Enter", LANDS.renamed);
    await expect(sheet()).not.toBeExisting();
    await expect($("main h1")).toHaveText(RENAMED);
    expect(storedNames()).toEqual(["Default", RENAMED]);
  });

  it("keyboard: deletes a world", async () => {
    await walk("Tab", [STOP.picker(newest), STOP.play, STOP.details, STOP.worlds, STOP.import, STOP.world]);
    await step("Enter", LANDS.worldMenuOpened);
    await step("Enter", LANDS.confirmationOpened);
    await expect(dialog().$("h2")).toHaveText(`Delete ${WORLD}?`);
    await step("Escape", STOP.world);
    expect(existsSync(worldFolder(RENAMED))).toBe(true);
    await step("Enter", LANDS.worldMenuOpened);
    await step("Enter", LANDS.confirmationOpened);
    await expect(dialog().$("h2")).toHaveText(`Delete ${WORLD}?`);
    await step("Tab", STOP.confirmDelete);
    await step("Enter", LANDS.lastWorldDeleted);
    await expect(dialog()).not.toBeExisting();
    expect(existsSync(worldFolder(RENAMED))).toBe(false);
  });

  it("keyboard: opens Settings and comes back to the profile", async () => {
    await walk("Shift+Tab", [STOP.details, STOP.play, STOP.picker(newest), STOP.options, STOP.account, STOP.settings]);
    await step("Enter", LANDS.settingsOpened);
    await expect($("main h1")).toHaveText("Settings");
    await walk("Tab", [STOP.account, STOP.import]);
    await walk("Shift+Tab", [STOP.account, STOP.settings, STOP.newProfile, STOP.profile(RENAMED)]);
    await step("Enter", STOP.profile(RENAMED));
    await expect($("main h1")).toHaveText(RENAMED);
  });

  it("keyboard: deletes the profile", async () => {
    await walk("Tab", [STOP.newProfile, STOP.settings, STOP.account, STOP.options]);
    await step("Enter", LANDS.optionsOpened);
    await walk("ArrowDown", [STOP.menuWindowSize, STOP.menuDuplicate, STOP.menuDelete]);
    await step("Enter", LANDS.confirmationOpened);
    await expect(dialog().$("h2")).toHaveText(`Delete ${RENAMED}?`);
    await step("Tab", STOP.confirmDelete);
    await step("Enter", LANDS.profileDeleted);
    await expect(dialog()).not.toBeExisting();
    await expect($("main h1")).toHaveText("Default");
    expect(storedNames()).toEqual(["Default"]);
  });
});
