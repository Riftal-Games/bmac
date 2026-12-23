import { spawnSync } from "node:child_process";
import {
  chmodSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  renameSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import { browser, $, expect } from "@wdio/globals";
import { alerts, dialog, expectDialogGone, reloadToSettings, requireTemporaryData, snapshot } from "../versions";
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

const DOOMED = "E2E Doomed";
const KEPT = "E2E Kept";
const WARNING = "Its 1 world and its packs are deleted too.";
const REFUSED = "Couldn't delete the profile. Restart your Mac and try again.";
// Every folder bmac keeps for a profile: PROFILE_FOLDERS in crates/launcher-core/src/paths.rs.
const PROFILE_FOLDERS = ["profile-data", "logs", "game-cache"];

/** The ids of the profiles this spec made, by name. Only these are ever deleted. */
const made = new Map<string, string>();
const idOf = (name: string) => made.get(name)!;

type Store = { schema: number; next_id: number; profiles: StoredProfile[] };
const store = () => JSON.parse(profilesText()) as Store;
const writeStore = (value: Store) => writeFileSync(path.join(dataDir, "profiles.json"), JSON.stringify(value));
const storedNames = () => store().profiles.map((profile) => profile.name);

/** Everything in the profile's folders, by path from the data folder. */
function filesOf(name: string): Record<string, string> {
  const found: Record<string, string> = {};
  for (const folder of PROFILE_FOLDERS) {
    for (const [at, held] of Object.entries(snapshot(path.join(dataDir, folder, idOf(name))))) {
      found[`${folder}/${idOf(name)}/${at}`] = held;
    }
  }
  return found;
}

const deletedFolders = () => readdirSync(dataDir).filter((entry) => entry.startsWith(".deleted-profile-"));

/** Gives the profile a made-up world, pack, log and cache file. */
function seed(name: string) {
  const id = idOf(name);
  const mojang = path.join(dataDir, "profile-data", id, "games/com.mojang");
  const files: [string, string][] = [
    [path.join(mojang, "minecraftWorlds/e2e-made-up/levelname.txt"), `World of ${name}`],
    [path.join(mojang, "minecraftWorlds/e2e-made-up/level.dat"), `made-up level of ${name}`],
    [path.join(mojang, "resource_packs/e2e-made-up/manifest.json"), `{"header":{"name":"Pack of ${name}"}}`],
    [path.join(dataDir, "logs", id, "e2e-made-up.log"), `made-up log of ${name}`],
    [path.join(dataDir, "game-cache", id, "e2e-made-up.cache"), `made-up cache of ${name}`],
  ];
  for (const [file, content] of files) {
    mkdirSync(path.dirname(file), { recursive: true });
    writeFileSync(file, content);
  }
}

async function createProfile(name: string) {
  await $('nav[aria-label="Library"]').$("button=New profile").click();
  const sheet = $('[role="dialog"]');
  await sheet.waitForDisplayed({ timeout: 15_000 });
  await sheet.$("input").setValue(name);
  await sheet.$('button[type="submit"]').click();
  await sheet.waitForExist({ reverse: true, timeout: 15_000 });
  await expect($("main h1")).toHaveText(name);
  made.set(name, storedProfile(name).id);
}

const sidebar = () =>
  browser.execute(() =>
    [...document.querySelectorAll('nav[aria-label="Library"] [role="group"] button')].map((button) => {
      const name = document.getElementById(button.getAttribute("aria-labelledby") ?? "")?.textContent ?? "";
      return button.getAttribute("aria-current") === "page" ? `${name} (selected)` : name;
    }),
  );

type Item = { reason: string | null; off: boolean };

const deleteItem = () =>
  browser.execute(() => {
    const text = (id: string | null) => (id ? (document.getElementById(id)?.textContent ?? null) : null);
    const item = [...document.querySelectorAll('[role="menu"] [role="menuitem"]')].find(
      (node) => text(node.getAttribute("aria-labelledby")) === "Delete",
    );
    return item
      ? { reason: text(item.getAttribute("aria-describedby")), off: item.getAttribute("aria-disabled") === "true" }
      : null;
  }) as Promise<Item | null>;

async function expectDeleteItem(wanted: Item) {
  let last: Item | null = null;
  await browser
    .waitUntil(async () => isDeepStrictEqual((last = await deleteItem()), wanted), { timeout: 15_000 })
    .catch(() => undefined);
  expect(last).toEqual(wanted);
}

/** Opens the options menu by keyboard, and waits until its first item has focus. */
async function openOptions() {
  await browser.execute(() =>
    document.querySelector<HTMLElement>('main button[aria-label="Profile options"]')?.focus(),
  );
  await browser.keys("Enter");
  await waitForFocus("Rename");
}

async function closeMenu() {
  await browser.keys("Escape");
  await $('[role="menu"]').waitForExist({ reverse: true, timeout: 5_000 });
}

/** What the open dialog shows, what names and describes it for a screen reader, and the focused element. */
const dialogNow = () =>
  browser.execute(() => {
    const box = document.querySelector('[role="alertdialog"]');
    if (!box) return null;
    const text = (attribute: string) =>
      document.getElementById(box.getAttribute(attribute) ?? "")?.textContent ?? null;
    return {
      name: text("aria-labelledby"),
      description: text("aria-describedby"),
      buttons: [...box.querySelectorAll("button")].map((button) => button.textContent ?? ""),
      focused: `${document.activeElement?.tagName} ${document.activeElement?.textContent}`,
    };
  });

/** Chooses Delete in the selected profile's menu by keyboard, and checks the whole of the dialog it opens. */
async function askToDelete(name: string) {
  await openOptions();
  for (const item of ["Window size", "Duplicate", "Delete"]) {
    await browser.keys("ArrowDown");
    await waitForFocus(item);
  }
  await browser.keys("Enter");
  await dialog().waitForDisplayed({ timeout: 10_000 });
  const wanted = {
    name: `Delete ${name}?`,
    description: WARNING,
    buttons: ["Cancel", "Delete"],
    focused: "BUTTON Cancel",
  };
  let last: unknown = null;
  await browser
    .waitUntil(async () => isDeepStrictEqual((last = await dialogNow()), wanted), { timeout: 10_000 })
    .catch(() => undefined);
  expect(last).toEqual(wanted);
}

/** Presses the dialog's Delete, for a profile this spec made in this run's temporary folder and for no other. */
async function confirmDelete(name: string) {
  requireTemporaryData();
  const id = made.get(name);
  if (!id || storedProfile(name).id !== id) throw new Error(`${name} is not this spec's profile, so it is not deleted`);
  await expect(dialog().$("h2")).toHaveText(`Delete ${name}?`);
  await dialog().$("button=Delete").click();
}

async function expectRefusal(name: string) {
  await expectDialogGone();
  await browser.waitUntil(async () => (await alerts()).includes(REFUSED), {
    timeout: 15_000,
    timeoutMsg: "the refusal line never showed",
  });
  expect(await alerts()).toEqual([REFUSED]);
  await expect($("main h1")).toHaveText(name);
  await expect(optionsButton()).toBeFocused();
  expect(await sidebar()).toEqual([`${DOOMED} (selected)`, KEPT]);
}

const mainAction = () => $("main button[data-main-action]");

const waitForMain = (label: string) =>
  browser.waitUntil(
    () =>
      browser.execute((wanted) => {
        const button = document.querySelector("main button[data-main-action]");
        return button?.textContent === wanted && !button.hasAttribute("aria-disabled");
      }, label),
    { timeout: 30_000, timeoutMsg: `the main action never became ${label}` },
  );

const thisRunsGames = () =>
  spawnSync("pgrep", ["-f", "--", dataDir], { encoding: "utf8" }).stdout.split("\n").filter(Boolean).map(Number);

async function screenshot(name: string) {
  // The running game's screen animates without end, so only the animations that end are waited for.
  await browser.waitUntil(
    () =>
      browser.execute(() =>
        document.getAnimations().every(
          (animation) =>
            animation.playState !== "running" || animation.effect?.getComputedTiming().endTime === Infinity,
        ),
      ),
    { timeout: 5_000, timeoutMsg: `the screen was still animating for ${name}` },
  );
  const folder = path.join(import.meta.dirname, "../screenshots");
  mkdirSync(folder, { recursive: true });
  await browser.saveScreenshot(path.join(folder, `T-159-e2e-${name}.png`));
}

describe("Deleting a profile and its worlds", () => {
  let found: Store | null = null;

  before(async () => {
    for (const value of [dataDir, gameClient, fakeGame]) expect(value).not.toBe("");
    requireTemporaryData();
    const next = `${gameClient}.next`;
    rmSync(next, { force: true });
    symlinkSync(fakeGame, next);
    renameSync(next, gameClient);
    expect(thisRunsGames()).toEqual([]);
    await selectProfile("Default");
    await waitForMain("Play");
    found = store();

    await createProfile(DOOMED);
    await createProfile(KEPT);
    seed(DOOMED);
    seed(KEPT);
    // Only these two are listed, so one is left after the delete. The others keep their folders.
    const current = store();
    writeStore({ ...current, profiles: current.profiles.filter((profile) => made.has(profile.name)) });
    await reloadToSettings();
    await selectProfile(DOOMED);
    expect(await sidebar()).toEqual([`${DOOMED} (selected)`, KEPT]);
  });

  after(async () => {
    for (const pid of thisRunsGames()) {
      try {
        process.kill(pid, "SIGKILL");
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== "ESRCH") throw error;
      }
    }
    // library.e2e.ts starts from the profiles this spec found. `next_id` stays, so that no id is given twice.
    if (found) {
      writeStore({ ...found, next_id: store().next_id });
      await reloadToSettings();
      await selectProfile("Default");
    }
  });

  it("delete profile: the dialog names the profile and its world, and Cancel has the focus", async () => {
    const data = snapshot(dataDir);
    await askToDelete(DOOMED);
    await screenshot("dialog");
    expect(snapshot(dataDir)).toEqual(data);
  });

  it("delete profile: Cancel leaves both profiles' files byte for byte", async () => {
    const files = { ...filesOf(DOOMED), ...filesOf(KEPT) };
    const profiles = profilesText();
    await dialog().$("button=Cancel").click();
    await expectDialogGone();
    await expect(optionsButton()).toBeFocused();
    expect({ ...filesOf(DOOMED), ...filesOf(KEPT) }).toEqual(files);
    expect(profilesText()).toBe(profiles);
    expect(await sidebar()).toEqual([`${DOOMED} (selected)`, KEPT]);
  });

  it("delete profile: Escape leaves both profiles' files byte for byte", async () => {
    const files = { ...filesOf(DOOMED), ...filesOf(KEPT) };
    const profiles = profilesText();
    await askToDelete(DOOMED);
    await browser.keys("Escape");
    await expectDialogGone();
    await expect(optionsButton()).toBeFocused();
    expect({ ...filesOf(DOOMED), ...filesOf(KEPT) }).toEqual(files);
    expect(profilesText()).toBe(profiles);
    expect(deletedFolders()).toEqual([]);
  });

  it("delete profile: is off while another profile's game runs, and on again after Stop", async () => {
    await selectProfile(KEPT);
    await waitForMain("Play");
    await mainAction().click();
    await waitForMain("Stop");
    expect(thisRunsGames()).toHaveLength(1);

    await selectProfile(DOOMED);
    const files = filesOf(DOOMED);
    await openOptions();
    await expectDeleteItem({ reason: "Stop the game first", off: true });
    await screenshot("off-while-playing");
    await closeMenu();
    expect(filesOf(DOOMED)).toEqual(files);
    expect(storedNames()).toEqual([DOOMED, KEPT]);

    await selectProfile(KEPT);
    await mainAction().click();
    await waitForMain("Play");
    await browser.waitUntil(() => thisRunsGames().length === 0, {
      timeout: 15_000,
      timeoutMsg: "the game was still running after Stop",
    });
    await selectProfile(DOOMED);
    await openOptions();
    await expectDeleteItem({ reason: null, off: false });
    await closeMenu();
  });

  it("delete profile: a linked folder refuses with one line and keeps the profile and its files", async () => {
    const logs = path.join(dataDir, "logs", idOf(DOOMED));
    const aside = path.join(dataDir, "e2e-linked-logs");
    const files = filesOf(DOOMED);
    const profiles = store();
    renameSync(logs, aside);
    try {
      symlinkSync(aside, logs);
      const data = snapshot(dataDir);
      await askToDelete(DOOMED);
      await confirmDelete(DOOMED);
      await expectRefusal(DOOMED);
      expect(snapshot(dataDir)).toEqual(data);
      expect(lstatSync(logs).isSymbolicLink()).toBe(true);
      await screenshot("refused-linked");
    } finally {
      if (lstatSync(logs, { throwIfNoEntry: false })?.isSymbolicLink()) rmSync(logs);
      renameSync(aside, logs);
    }
    expect(filesOf(DOOMED)).toEqual(files);
    expect(store()).toEqual(profiles);
  });

  // `logs` is the second folder a delete moves, so the first one is moved and has to come back.
  it("delete profile: an unwritable folder refuses with one line and puts back what it had moved", async () => {
    const logs = path.join(dataDir, "logs");
    const mode = statSync(logs).mode & 0o7777;
    const files = filesOf(DOOMED);
    const profiles = store();
    chmodSync(logs, 0o500);
    try {
      await askToDelete(DOOMED);
      await confirmDelete(DOOMED);
      await expectRefusal(DOOMED);
      expect(filesOf(DOOMED)).toEqual(files);
      expect(store()).toEqual(profiles);
      expect(deletedFolders()).toEqual([]);
    } finally {
      chmodSync(logs, mode);
    }
  });

  it("delete profile: Delete removes all of that profile's folders and nothing else", async () => {
    const id = idOf(DOOMED);
    const data = snapshot(dataDir);
    for (const folder of PROFILE_FOLDERS) expect(existsSync(path.join(dataDir, folder, id))).toBe(true);
    const under = (prefix: string) => Object.keys(data).filter((at) => at.startsWith(prefix));
    expect(under("./versions/").length).toBeGreaterThan(0);
    expect(under("./launch-files/").length).toBeGreaterThan(0);
    const kept = filesOf(KEPT);

    await askToDelete(DOOMED);
    // Choosing Delete again drops the line of the refusal before it.
    expect(await alerts()).toEqual([]);
    await confirmDelete(DOOMED);
    await expectDialogGone();
    await browser.waitUntil(async () => isDeepStrictEqual(await sidebar(), [`${KEPT} (selected)`]), {
      timeout: 15_000,
      timeoutMsg: "the deleted profile never left the sidebar",
    });
    await expect($("main h1")).toHaveText(KEPT);
    expect(await alerts()).toEqual([]);
    // Focus goes to the selected profile in the sidebar (T-045).
    await expect($('nav[aria-label="Library"] [aria-current="page"]')).toBeFocused();

    expect(storedNames()).toEqual([KEPT]);
    for (const folder of PROFILE_FOLDERS) {
      expect(lstatSync(path.join(dataDir, folder, id), { throwIfNoEntry: false })).toBeUndefined();
    }
    expect(deletedFolders()).toEqual([]);
    const gone = PROFILE_FOLDERS.map((folder) => `./${folder}/${id}`);
    const wanted = Object.fromEntries(
      Object.entries(data).filter(([at]) => !gone.some((prefix) => at.startsWith(`${prefix}/`))),
    );
    const now = snapshot(dataDir);
    delete wanted["./profiles.json"];
    delete now["./profiles.json"];
    expect(now).toEqual(wanted);
    expect(filesOf(KEPT)).toEqual(kept);
    await screenshot("library-after");
  });

  it("delete profile: is off for the only profile left", async () => {
    const files = filesOf(KEPT);
    await openOptions();
    await expectDeleteItem({ reason: "Keep at least one profile", off: true });
    await screenshot("off-for-last");
    await closeMenu();
    expect(filesOf(KEPT)).toEqual(files);
    expect(storedNames()).toEqual([KEPT]);
  });
});
