import { spawn, spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import { browser, $, expect } from "@wdio/globals";
import { reloadPage } from "../windowBlur";
import {
  dataDir,
  optionsButton,
  profilesText,
  selectProfile,
  storedProfile,
  waitForFocus,
  type StoredProfile,
} from "../windowSize";

// Needs the sign-in and the installed version that google-download.e2e.ts leaves.
const gameClient = process.env.BMAC_E2E_GAME_CLIENT ?? "";
const fakeGame = process.env.BMAC_E2E_FAKE_GAME ?? "";

const SOURCE = "E2E Source";
const COPY = `${SOURCE} copy`;
const WORLD = "Made-up E2E World";
const SIZE = { width: 1600, height: 900 };
const UNCOPYABLE = "This profile has a link or special file. Remove it, then try again.";
const STOP_FIRST = "Stop the game first";
const WAIT = "Wait for the duplicate to finish";

const profilesFile = () => path.join(dataDir, "profiles.json");
const stored = () => (JSON.parse(profilesText()) as { profiles: StoredProfile[] }).profiles;
const storedNames = () => stored().map((profile) => profile.name);
const profileData = () => path.join(dataDir, "profile-data");
const dataOf = (id: string) => path.join(profileData(), id);
const worldsOf = (id: string) => path.join(dataOf(id), "games/com.mojang/minecraftWorlds");
const dataFolders = () => (existsSync(profileData()) ? readdirSync(profileData()).sort() : []);

const sidebar = () =>
  browser.execute(() =>
    [...document.querySelectorAll('nav[aria-label="Library"] [role="group"] button')].map((button) => ({
      name: document.getElementById(button.getAttribute("aria-labelledby") ?? "")?.textContent ?? "",
      selected: button.getAttribute("aria-current") === "page",
    })),
  );
const sidebarNames = async () => (await sidebar()).map((row) => row.name);
const selected = async () => (await sidebar()).filter((row) => row.selected).map((row) => row.name);

type Item = { label: string; reason: string | null; off: boolean; busy: boolean };

/** The open menu's items, or none when no menu is open. */
const menuItems = () =>
  browser.execute(() => {
    const text = (id: string | null) => (id ? (document.getElementById(id)?.textContent ?? null) : null);
    return [...document.querySelectorAll('[role="menu"] [role="menuitem"]')].map((item) => ({
      label: text(item.getAttribute("aria-labelledby")) ?? "",
      reason: text(item.getAttribute("aria-describedby")),
      off: item.getAttribute("aria-disabled") === "true",
      busy: item.getAttribute("aria-busy") === "true",
    }));
  }) as Promise<Item[]>;

const menuItem = async (label: string) => (await menuItems()).find((item) => item.label === label);

async function expectItem(label: string, wanted: Omit<Item, "label">) {
  let last: Item | undefined;
  await browser
    .waitUntil(
      async () => {
        last = await menuItem(label);
        return isDeepStrictEqual(last, { label, ...wanted });
      },
      { timeout: 15_000 },
    )
    .catch(() => undefined);
  expect(last).toEqual({ label, ...wanted });
}

const on = { reason: null, off: false, busy: false };

/** Opens the options menu by keyboard, and waits until its first item has focus. */
async function openMenu() {
  await browser.execute(() =>
    document.querySelector<HTMLElement>('main button[aria-label="Profile options"]')?.focus(),
  );
  await browser.keys("Enter");
  await waitForFocus("Rename");
}

async function closeMenu() {
  await browser.keys("Escape");
  await $('[role="menu"]').waitForExist({ reverse: true, timeout: 15_000 });
}

/** Chooses Duplicate by keyboard alone. */
async function duplicate() {
  await openMenu();
  await browser.keys("ArrowDown");
  await waitForFocus("Window size");
  await browser.keys("ArrowDown");
  await waitForFocus("Duplicate");
  await browser.keys("Enter");
}

const mainAction = () => $("main button[data-main-action]");

async function waitForMain(label: string, enabled: boolean) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (wanted, isOn) => {
          const button = document.querySelector("main button[data-main-action]");
          return button?.textContent === wanted && button.hasAttribute("aria-disabled") !== isOn;
        },
        label,
        enabled,
      ),
    { timeout: 30_000, timeoutMsg: `the main action never became ${label}, ${enabled ? "on" : "off"}` },
  );
}

/** Presses the greyed Play and checks the tooltip that gives its reason. */
async function expectPlayWaits() {
  await waitForMain("Play", false);
  await mainAction().click();
  const tip = $('[role="tooltip"]');
  await tip.waitForExist({ timeout: 10_000 });
  await expect(tip).toHaveText(WAIT);
}

const worldRows = () =>
  browser.execute(() =>
    [...document.querySelectorAll('main [role="tabpanel"][data-state="active"] tbody tr th span[title]')].map(
      (name) => name.textContent ?? "",
    ),
  );

async function expectWorlds(wanted: string[]) {
  const tab = $('main [role="tablist"]').$("button=Worlds");
  // Left alone when already shown, so that focus stays where it is.
  if ((await tab.getAttribute("aria-selected")) !== "true") await tab.click();
  if ((await tab.getAttribute("aria-selected")) !== "true") {
    const found = await tab;
    await browser.execute((element) => (element as unknown as HTMLElement).focus(), found);
  }
  await browser
    .waitUntil(async () => JSON.stringify(await worldRows()) === JSON.stringify(wanted), { timeout: 15_000 })
    .catch(() => undefined);
  expect(await worldRows()).toEqual(wanted);
}

/**
 * A screenshot for review. It waits for the animations that end, and takes the picture anyway if they have not, so
 * that no test's result hangs on an animation.
 */
async function screenshot(name: string) {
  await browser
    .waitUntil(
      () =>
        browser.execute(() =>
          document.getAnimations().every(
            (animation) =>
              animation.playState !== "running" || animation.effect?.getComputedTiming().endTime === Infinity,
          ),
        ),
      { timeout: 5_000 },
    )
    .catch(() => console.log(`duplicate: the screen was still animating for ${name}`));
  const folder = path.join(import.meta.dirname, "../screenshots");
  mkdirSync(folder, { recursive: true });
  await browser.saveScreenshot(path.join(folder, `T-136-e2e-${name}.png`));
}

/**
 * Holds the lock a duplicate takes before it copies, as another bmac would, so that the app's call stays running
 * until the returned function lets go.
 */
async function holdCopies() {
  const holder = spawn(
    "/usr/bin/lockf",
    ["-k", path.join(dataDir, ".game-running.lock"), "/bin/sh", "-c", "echo held; exec cat"],
    { stdio: ["pipe", "pipe", "inherit"] },
  );
  await new Promise<void>((resolve, reject) => {
    holder.stdout.once("data", () => resolve());
    holder.once("exit", (code) => reject(new Error(`lockf exited with ${code}`)));
  });
  const exited = new Promise((resolve) => holder.once("exit", resolve));
  return async () => {
    holder.stdin.end();
    await exited;
  };
}

function useClient(target: string) {
  const next = `${gameClient}.next`;
  rmSync(next, { force: true });
  symlinkSync(target, next);
  renameSync(next, gameClient);
}

const thisRunsGames = () =>
  spawnSync("pgrep", ["-f", "--", dataDir], { encoding: "utf8" }).stdout.split("\n").filter(Boolean).map(Number);

describe("Duplicate in the profile's options menu", () => {
  let profilesBefore = "";
  let foldersBefore: string[] = [];
  let sourceId = "";
  let release: (() => Promise<void>) | null = null;

  before(async () => {
    for (const value of [dataDir, gameClient, fakeGame]) expect(value).not.toBe("");
    useClient(fakeGame);
    expect(thisRunsGames()).toEqual([]);
    await selectProfile("Default");
    await waitForMain("Play", true);
    profilesBefore = profilesText();
    foldersBefore = dataFolders();

    await $('nav[aria-label="Library"]').$("button=New profile").click();
    const sheet = $('[role="dialog"]');
    await sheet.waitForDisplayed({ timeout: 15_000 });
    await sheet.$("input").setValue(SOURCE);
    await sheet.$('button[type="submit"]').click();
    await sheet.waitForExist({ reverse: true, timeout: 15_000 });
    await expect($("main h1")).toHaveText(SOURCE);

    const file = JSON.parse(profilesText()) as { profiles: StoredProfile[] };
    const source = file.profiles.find((profile) => profile.name === SOURCE)!;
    source.window = SIZE;
    sourceId = source.id;
    writeFileSync(profilesFile(), JSON.stringify(file));

    const world = path.join(worldsOf(sourceId), "e2e-made-up");
    mkdirSync(world, { recursive: true });
    writeFileSync(path.join(world, "levelname.txt"), WORLD);
    writeFileSync(path.join(world, "level.dat"), "e2e");
    writeFileSync(path.join(dataOf(sourceId), "e2e-elsewhere.txt"), "not copied");
    writeFileSync(path.join(dataOf(sourceId), "games/com.mojang/e2e-elsewhere.txt"), "not copied");
    // The lists load on selection.
    await selectProfile("Default");
    await selectProfile(SOURCE);
    await expectWorlds([WORLD]);
    await waitForMain("Play", true);
  });

  after(async () => {
    await release?.();
    useClient(fakeGame);
    for (const pid of thisRunsGames()) {
      try {
        process.kill(pid, "SIGKILL");
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== "ESRCH") throw error;
      }
    }
    // library.e2e.ts starts from the profiles this spec found, a failed run included.
    if (profilesBefore) {
      writeFileSync(profilesFile(), profilesBefore);
      for (const folder of dataFolders()) {
        if (!foldersBefore.includes(folder)) rmSync(dataOf(folder), { recursive: true, force: true });
      }
      await reloadPage();
    }
  });

  it("duplicate: a link in the source's worlds says so and adds no profile", async () => {
    const link = path.join(worldsOf(sourceId), "e2e-made-up/link");
    symlinkSync(profilesFile(), link);
    const profiles = profilesText();
    const folders = dataFolders();
    const names = await sidebarNames();
    try {
      await duplicate();
      const line = $("main").$(`[role="alert"]*=${UNCOPYABLE}`);
      await line.waitForExist({ timeout: 30_000 });
      await expect(line).toHaveText(UNCOPYABLE);
      await $('[role="menu"]').waitForExist({ reverse: true, timeout: 15_000 });
      expect(profilesText()).toBe(profiles);
      expect(dataFolders()).toEqual(folders);
      expect(await sidebarNames()).toEqual(names);
      expect(await selected()).toEqual([SOURCE]);
      await screenshot("failure-line");
    } finally {
      rmSync(link);
    }
  });

  it("duplicate: by keyboard, the copy is last, selected, focused and lists the world", async () => {
    const names = await sidebarNames();
    const source = storedProfile(SOURCE);
    await openMenu();
    expect((await menuItems()).map((item) => item.label)).toEqual(["Rename", "Window size", "Duplicate", "Delete"]);
    await expectItem("Duplicate", on);
    await screenshot("menu");
    await closeMenu();

    await duplicate();
    await expect($("main h1")).toHaveText(COPY, { wait: 30_000 });
    await $('[role="menu"]').waitForExist({ reverse: true, timeout: 15_000 });
    await expect(optionsButton()).toBeFocused();
    expect(await sidebarNames()).toEqual([...names, COPY]);
    expect(await selected()).toEqual([COPY]);
    await expect($("main")).not.toHaveText(expect.stringContaining(UNCOPYABLE));

    const copy = storedProfile(COPY);
    expect(stored().at(-1)).toEqual(copy);
    expect(copy.id).not.toBe(source.id);
    expect(copy.version).not.toBeNull();
    expect({ version: copy.version, window: copy.window }).toEqual({ version: source.version, window: SIZE });
    expect(storedProfile(SOURCE)).toEqual(source);
    expect(readFileSync(path.join(worldsOf(copy.id), "e2e-made-up/levelname.txt"), "utf8")).toBe(WORLD);
    expect(existsSync(path.join(dataOf(copy.id), "e2e-elsewhere.txt"))).toBe(false);
    expect(existsSync(path.join(dataOf(copy.id), "games/com.mojang/e2e-elsewhere.txt"))).toBe(false);

    await expectWorlds([WORLD]);
    await screenshot("copy");
    // Read again, so that a later step of the menu closing can't have taken it.
    await expect(optionsButton()).toBeFocused();
    await selectProfile(SOURCE);
    await expectWorlds([WORLD]);
  });

  it("duplicate: while it runs the item is busy, Play is off everywhere and Delete is off for the source", async () => {
    await selectProfile(SOURCE);
    await waitForMain("Play", true);
    const names = await sidebarNames();
    const profiles = profilesText();
    release = await holdCopies();

    await duplicate();
    await expectItem("Duplicate", { reason: null, off: true, busy: true });
    await expectItem("Delete", { reason: WAIT, off: true, busy: false });
    await screenshot("busy-menu");
    await browser.keys("Enter");
    await closeMenu();
    await expectPlayWaits();
    await screenshot("play-waits");

    await selectProfile("Default");
    await expectPlayWaits();
    await openMenu();
    await expectItem("Duplicate", { reason: null, off: true, busy: true });
    await expectItem("Delete", on);
    await closeMenu();
    expect(profilesText()).toBe(profiles);

    await release();
    release = null;
    await browser.waitUntil(async () => (await sidebarNames()).length === names.length + 1, {
      timeout: 30_000,
      timeoutMsg: "the copy never joined the sidebar",
    });
    expect(await sidebarNames()).toEqual([...names, COPY]);
    // The player moved on, so the copy does not take the selection.
    expect(await selected()).toEqual(["Default"]);
    await waitForMain("Play", true);
    await openMenu();
    await expectItem("Duplicate", on);
    await closeMenu();
    // The second press added nothing.
    expect(storedNames()).toEqual([...names, COPY]);
  });

  it("duplicate: is off in another profile while a game runs, and on again once it stops", async () => {
    await selectProfile(SOURCE);
    await waitForMain("Play", true);
    await mainAction().click();
    await waitForMain("Stop", true);
    expect(thisRunsGames()).toHaveLength(1);
    const profiles = profilesText();

    await selectProfile("Default");
    await openMenu();
    await expectItem("Duplicate", { reason: STOP_FIRST, off: true, busy: false });
    await screenshot("off-while-playing");
    await closeMenu();
    expect(profilesText()).toBe(profiles);

    await selectProfile(SOURCE);
    await mainAction().click();
    await waitForMain("Play", true);
    await browser.waitUntil(() => thisRunsGames().length === 0, {
      timeout: 15_000,
      timeoutMsg: "the game was still running after Stop",
    });
    await selectProfile("Default");
    await openMenu();
    await expectItem("Duplicate", on);
    await closeMenu();
  });
});
