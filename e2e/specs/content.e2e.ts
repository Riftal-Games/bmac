import { spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import {
  chmodSync,
  closeSync,
  constants,
  cpSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmdirSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import { browser, $, expect } from "@wdio/globals";
import { keychainState, UNREADABLE } from "../keychain";
import { reloadPage } from "../windowBlur";

// Set by wdio.conf.ts, which starts the mock, makes the data folder and builds the stand-in game client.
const mockUrl = process.env.BMAC_E2E_MOCK_URL ?? "";
const dataDir = process.env.BMAC_E2E_DATA_DIR ?? "";
const gameClient = process.env.BMAC_E2E_GAME_CLIENT ?? "";
const fakeGame = process.env.BMAC_E2E_FAKE_GAME ?? "";
// The app's `BMAC_PICK_FILES`: what the next Import picks.
const pickFiles = process.env.BMAC_E2E_PICK_FILES ?? "";

const WORLD = "E2E World";
const PACK = "E2E Pack";
const NOT_CONTENT = "That file isn't a world or pack";
const PLAYING = "Stop the game to import";
const NO_DELETE_WHILE_PLAYING = "Stop the game to delete";
const COULD_NOT_DELETE = `Couldn't delete ${WORLD}`;
// The second profile, which holds copies of Default's items under the same ids.
const COPY = "E2E Copy";
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

type Tab = "Worlds" | "Add-ons" | "Resource packs";
type PackRow = { name: string; version: string | null; image: { width: number; height: number } | null };
type Lists = { worlds: string[]; addOns: PackRow[]; resourcePacks: PackRow[] };

type MockState = { foreign: string[]; accept_tos: number; newest: string };

async function mockState(): Promise<MockState> {
  const response = await fetch(`${mockUrl}/__mock/state`);
  return (await response.json()) as MockState;
}

let fixtures = "";
let worldFile = "";
let packFile = "";
let otherFile = "";

/** A zip at `fixtures/name` holding `files`, made for this run. */
function zip(name: string, files: Record<string, string | Buffer>): string {
  const source = mkdtempSync(path.join(fixtures, "source-"));
  for (const [file, contents] of Object.entries(files)) writeFileSync(path.join(source, file), contents);
  const target = path.join(fixtures, name);
  const made = spawnSync("/usr/bin/zip", ["-q", target, ...Object.keys(files)], { cwd: source });
  if (made.status !== 0) throw new Error(`zip of ${name} failed with ${made.status}`);
  return target;
}

const picks = (...files: string[]) => writeFileSync(pickFiles, files.map((file) => `${file}\n`).join(""));

/**
 * Whether this run's app has the pick list in its environment. Without it Import opens the real file panel, so
 * nothing presses Import before this holds. The environment is never printed.
 */
function appReadsPickList(): boolean {
  const binary = path.resolve(import.meta.dirname, "../../target/debug/bmac-app");
  const found = spawnSync("pgrep", ["-f", binary], { encoding: "utf8" });
  const environments = found.stdout
    .split("\n")
    .filter(Boolean)
    .map((pid) => spawnSync("ps", ["eww", "-o", "command=", "-p", pid], { encoding: "utf8" }).stdout)
    .filter((environment) => environment.includes(`BMAC_DATA_DIR=${dataDir}`));
  return environments.length === 1 && environments[0].includes(`BMAC_PICK_FILES=${pickFiles}`);
}

const profilesFile = () => path.join(dataDir, "profiles.json");

const profileId = (name = "Default") =>
  (JSON.parse(readFileSync(profilesFile(), "utf8")) as { profiles: { id: string; name: string }[] }).profiles.find(
    (profile) => profile.name === name,
  )!.id;

const profileDir = (name = "Default") => path.join(dataDir, "profile-data", profileId(name));
const gameFolder = (kind: string) => path.join(profileDir(), "games/com.mojang", kind);
const entries = (folder: string) => (existsSync(folder) ? readdirSync(folder).sort() : []);

/** The names the profile's worlds have on disk. */
const worldsOnDisk = () =>
  entries(gameFolder("minecraftWorlds")).map((id) =>
    readFileSync(path.join(gameFolder("minecraftWorlds"), id, "levelname.txt"), "utf8"),
  );

/** Every entry of the three game folders, as `kind/id`. */
const contentOnDisk = () =>
  ["minecraftWorlds", "behavior_packs", "resource_packs"].flatMap((kind) =>
    entries(gameFolder(kind)).map((id) => `${kind}/${id}`),
  );

/** Every folder of the profile's data, the profile's own folder included. */
function folders(root = profileDir()): string[] {
  if (!existsSync(root)) return [];
  const inside = readdirSync(root, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .flatMap((entry) => folders(path.join(root, entry.name)));
  return [root, ...inside];
}

let contentBefore: string[] = [];
let foldersBefore: string[] = [];

/** Removes what this spec imported, and the folders the imports made once they are empty. */
function removeImported() {
  for (const item of contentOnDisk()) {
    if (contentBefore.includes(item)) continue;
    const [kind, id] = item.split("/");
    const target = path.join(gameFolder(kind), id);
    const file = kind === "minecraftWorlds" ? "levelname.txt" : "manifest.json";
    const text = readFileSync(path.join(target, file), "utf8");
    if (text.includes(WORLD) || text.includes(PACK)) rmSync(target, { recursive: true });
  }
  // Deepest first, so a parent is empty by the time it is reached.
  for (const folder of folders().sort((a, b) => b.length - a.length)) {
    if (!foldersBefore.includes(folder) && readdirSync(folder).length === 0) rmdirSync(folder);
  }
}

/**
 * Waits until every animation that ends has ended, so a screenshot shows the settled screen. A running game keeps
 * one that loops.
 */
const still = () =>
  browser.waitUntil(
    () =>
      browser.execute(() =>
        document.getAnimations().every((animation) => animation.effect?.getComputedTiming().iterations === Infinity),
      ),
    { timeout: 5_000, timeoutMsg: "the screen was still animating after 5 s" },
  );

const importButton = () => $("main").$("button*=Import");

type ImportState = { off: boolean; busy: boolean; lines: string[]; described: string | null };

/** The Import button as drawn, the lines under the tab row, and the line the button points at. */
const importState = () =>
  browser.execute(() => {
    const root = document.querySelector('main [role="tablist"]')!.parentElement!.parentElement!;
    const button = [...root.querySelectorAll("button")].find((each) => each.textContent === "Import")!;
    const described = button.getAttribute("aria-describedby");
    return {
      off: button.getAttribute("aria-disabled") === "true",
      busy: button.getAttribute("aria-busy") === "true",
      lines: [...root.querySelectorAll(':scope > [role="alert"]')].map((line) => line.textContent ?? ""),
      described: described ? (document.getElementById(described)?.textContent ?? null) : null,
    };
  }) as Promise<ImportState>;

const idle: ImportState = { off: false, busy: false, lines: [], described: null };

/** Waits until the button and the lines under the tabs are exactly `wanted`. */
async function expectImport(wanted: ImportState) {
  let last: ImportState | undefined;
  try {
    await browser.waitUntil(
      async () => {
        last = await importState();
        return isDeepStrictEqual(last, wanted);
      },
      { timeout: 10_000 },
    );
  } catch {
    throw new Error(`Import shows ${JSON.stringify(last)}, not ${JSON.stringify(wanted)}`);
  }
}

/**
 * Presses Import and waits for the import it starts to end. The button's spinner can come and go between two
 * commands, so the page records it: without that, a press that did nothing would look like a cancel.
 */
async function runImport() {
  await browser.execute(() => {
    const button = [...document.querySelectorAll("main button")].find((each) => each.textContent === "Import")!;
    const seen = { busy: false };
    (window as unknown as { imported: { busy: boolean } }).imported = seen;
    const observer = new MutationObserver(() => {
      if (button.getAttribute("aria-busy") === "true") seen.busy = true;
    });
    observer.observe(button, { attributes: true, attributeFilter: ["aria-busy"] });
  });
  await importButton().click();
  await browser.waitUntil(
    () =>
      browser.execute(
        () =>
          (window as unknown as { imported: { busy: boolean } }).imported.busy &&
          !document.querySelector('main button[aria-busy="true"]'),
      ),
    { timeout: 15_000, timeoutMsg: "Import never started an import that ended" },
  );
}

const selectedTab = () =>
  browser.execute(() => document.querySelector('main [role="tab"][aria-selected="true"]')?.textContent ?? "");

async function showTab(label: Tab) {
  const tab = $('main [role="tablist"]').$(`button=${label}`);
  await tab.click();
  // Radix picks a tab on mousedown; where a WebDriver click sends none, focusing the tab picks it.
  if ((await tab.getAttribute("aria-selected")) !== "true") {
    // Awaited first: `execute` hands the page an element, but not the `$` chain that stands for one.
    const found = await tab;
    await browser.execute((element) => (element as unknown as HTMLElement).focus(), found);
  }
  await expect(tab).toHaveAttribute("aria-selected", "true");
}

/** The shown tab's panel: whether its list has loaded, its world rows' names and its pack rows. */
const panel = () =>
  browser.execute(() => {
    const shown = document.querySelector('main [role="tabpanel"][data-state="active"]');
    return {
      loading: !shown || shown.querySelector('[role="status"]') !== null,
      empty: shown?.textContent ?? "",
      worlds: [...(shown?.querySelectorAll("tbody tr th span[title]") ?? [])].map((name) => name.textContent ?? ""),
      packs: [...(shown?.querySelectorAll("li") ?? [])].map((row) => {
        const [name, version] = [...row.querySelectorAll(":scope > span[title]")];
        const image = row.querySelector("img");
        return {
          name: name?.textContent ?? "",
          version: version?.textContent ?? null,
          image: image ? { width: image.naturalWidth, height: image.naturalHeight } : null,
        };
      }),
    };
  });

const emptyLine: Record<Tab, string> = {
  Worlds: "No worlds yet",
  "Add-ons": "No add-ons yet",
  "Resource packs": "No resource packs yet",
};

/** The panel of `tab`, once its list or its empty line is drawn. */
async function loaded(tab: Tab) {
  await showTab(tab);
  await browser.waitUntil(
    async () => {
      const { loading, empty, worlds, packs } = await panel();
      return !loading && (worlds.length > 0 || packs.length > 0 || empty === emptyLine[tab]);
    },
    { timeout: 10_000, timeoutMsg: `the ${tab} list never loaded` },
  );
  return panel();
}

/** All three lists. The Worlds tab is left selected. */
async function lists(): Promise<Lists> {
  const addOns = (await loaded("Add-ons")).packs;
  const resourcePacks = (await loaded("Resource packs")).packs;
  const worlds = (await loaded("Worlds")).worlds;
  return { worlds, addOns, resourcePacks };
}

let listsBefore: Lists;

const importedPack: PackRow = { name: PACK, version: "1.0.0", image: { width: 1, height: 1 } };

/** The lists with the imported world and pack in them. */
const withImports = (): Lists => ({
  worlds: [...listsBefore.worlds, WORLD],
  addOns: listsBefore.addOns,
  resourcePacks: [...listsBefore.resourcePacks, importedPack],
});

type Kind = "world" | "resource_pack";
type Tree = Record<string, string>;

/** Every entry under `root` by its relative path: a file as the hash of its bytes, anything else as what it is. */
function tree(root: string): Tree {
  const found: Tree = {};
  for (const name of readdirSync(root, { recursive: true, encoding: "utf8" }).sort()) {
    const file = path.join(root, name);
    const stats = lstatSync(file);
    found[name] = stats.isFile()
      ? createHash("sha256").update(readFileSync(file)).digest("hex")
      : stats.isDirectory()
        ? "folder"
        : "other";
  }
  return found;
}

/** `before` less the entry `gone` and everything under it, which `before` must hold. */
function less(before: Tree, gone: string): Tree {
  expect(before[gone]).toBe("folder");
  return Object.fromEntries(
    Object.entries(before).filter(([name]) => name !== gone && !name.startsWith(`${gone}/`)),
  );
}

const itemPath = (kind: Kind, id: string) =>
  path.join("games/com.mojang", kind === "world" ? "minecraftWorlds" : "resource_packs", id);

const rowButton = (name: string, kind: Kind, id: string) =>
  `main button[aria-label="More actions for ${name}"][data-row-kind="${kind}"][data-row-id="${id}"]`;

/** The ids of the shown tab's rows of `kind`, in the order drawn. */
const rowIds = (kind: Kind) =>
  browser.execute(
    (wanted) =>
      [...document.querySelectorAll<HTMLElement>(`main [role="tabpanel"][data-state="active"] [data-row-id]`)]
        .filter((button) => button.dataset.rowKind === wanted)
        .map((button) => button.dataset.rowId ?? ""),
    kind,
  );

/** Waits until `selector` and everything around it is fully opaque: a dialog or menu has finished fading in. */
const shown = (selector: string) =>
  browser.waitUntil(
    () =>
      browser.execute((target) => {
        let node: Element | null = document.querySelector(target);
        if (!node) return false;
        for (; node; node = node.parentElement) if (getComputedStyle(node).opacity !== "1") return false;
        return true;
      }, selector),
    { timeout: 5_000, timeoutMsg: `${selector} never finished fading in` },
  );

const gone = (selector: string) => $(selector).waitForExist({ reverse: true, timeout: 10_000 });

// Radix opens a menu on pointerdown, which a WebDriver click may not send, so the keyboard opens it.
async function openMenu(trigger: string) {
  await $(trigger).waitForExist({ timeout: 10_000 });
  await browser.execute((selector) => document.querySelector<HTMLElement>(selector)?.focus(), trigger);
  await browser.keys("Enter");
  await shown('[role="menu"]');
}

/** The open menu's items: each label, the line under it and whether it is off. */
const menuItems = () =>
  browser.execute(() => {
    const text = (id: string | null) => (id ? (document.getElementById(id)?.textContent ?? null) : null);
    return [...document.querySelectorAll('[role="menu"] [role="menuitem"]')].map((item) => ({
      label: text(item.getAttribute("aria-labelledby")) ?? item.textContent,
      reason: text(item.getAttribute("aria-describedby")),
      off: item.getAttribute("aria-disabled") === "true",
    }));
  });

const deleteOn = [{ label: "Delete", reason: null, off: false }];

/** Chooses the open menu's Delete, by a click or by Enter on it where the click doesn't land. */
async function chooseDelete() {
  await $('[role="menu"] [role="menuitem"]').click();
  if (await $('[role="menu"]').isExisting()) {
    await browser.execute(() => document.querySelector<HTMLElement>('[role="menu"] [role="menuitem"]')?.focus());
    await browser.keys("Enter");
  }
  await gone('[role="menu"]');
  await shown('[role="alertdialog"]');
}

/**
 * Chooses the open menu's Delete while it is off, by a click and by Enter, and checks that the item got both and
 * that nothing came of them.
 */
async function chooseOffDelete() {
  await browser.execute(() => {
    const seen = { presses: 0 };
    (window as unknown as { chosen: { presses: number } }).chosen = seen;
    document.querySelector('[role="menu"] [role="menuitem"]')!.addEventListener("click", () => (seen.presses += 1));
  });
  await $('[role="menu"] [role="menuitem"]').click();
  await browser.execute(() => document.querySelector<HTMLElement>('[role="menu"] [role="menuitem"]')?.focus());
  await browser.keys("Enter");
  expect(
    await browser.execute(() => (window as unknown as { chosen: { presses: number } }).chosen.presses),
  ).toBeGreaterThanOrEqual(2);
  // Long enough for a confirmation to open or a delete to land.
  await browser.pause(1_000);
  await expect($('[role="alertdialog"]')).not.toBeExisting();
  await expect($('[role="menu"]')).toBeDisplayed();
}

async function closeMenu() {
  await browser.keys("Escape");
  await gone('[role="menu"]');
}

const dialogText = () =>
  browser.execute(() => {
    const dialog = document.querySelector('[role="alertdialog"]')!;
    return {
      title: dialog.querySelector("h2")?.textContent ?? "",
      buttons: [...dialog.querySelectorAll("button")].map((button) => button.textContent ?? ""),
      all: dialog.textContent ?? "",
    };
  });

/** Presses the confirmation's button and waits for the dialog to go. */
async function answer(button: "Cancel" | "Delete") {
  await $('[role="alertdialog"]').$(`button=${button}`).click();
  await gone('[role="alertdialog"]');
}

/** What has focus: a row's menu button as `kind/id`, a tab as `tab <label>`, else its tag. */
const focused = () =>
  browser.execute(() => {
    const active = document.activeElement as HTMLElement | null;
    if (active?.dataset.rowId) return `${active.dataset.rowKind}/${active.dataset.rowId}`;
    if (active?.getAttribute("role") === "tab") return `tab ${active.textContent}`;
    return active?.tagName ?? "";
  });

async function expectFocus(wanted: string) {
  await browser.waitUntil(async () => (await focused()) === wanted, { timeout: 5_000 }).catch(() => undefined);
  expect(await focused()).toBe(wanted);
}

async function selectProfile(name: string) {
  await $('nav[aria-label="Library"] [role="group"]').$(`button*=${name}`).click();
  await expect($("main h1")).toHaveText(name);
}

/** Puts a FIFO where the pick list is, so the app's next read of it waits until [`releaseImport`]. */
function holdNextImport() {
  rmSync(pickFiles);
  const made = spawnSync("/usr/bin/mkfifo", [pickFiles]);
  if (made.status !== 0) throw new Error(`mkfifo failed with ${made.status}`);
}

/** Whether an import was waiting on the FIFO. If so it now reads an empty list, which is a cancel. */
async function releaseImport(): Promise<boolean> {
  let writer: number;
  try {
    // Without a reader this fails instead of blocking.
    writer = openSync(pickFiles, constants.O_WRONLY | constants.O_NONBLOCK);
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "ENXIO") throw error;
    return false;
  }
  // A reader blocked in its open can sleep on if the writer is gone before it wakes.
  await browser.pause(100);
  closeSync(writer);
  return true;
}

/** The pick list as an empty file again, whatever is there now. */
async function restorePickList() {
  if (!pickFiles) return;
  if (existsSync(pickFiles) && statSync(pickFiles).isFIFO()) {
    await releaseImport();
    rmSync(pickFiles);
  }
  picks();
}

const mainAction = () => $("main button[data-main-action]");

async function waitForAction(label: string, timeout = 30_000) {
  await browser.waitUntil(
    async () => (await mainAction().getText()) === label && (await mainAction().getAttribute("aria-disabled")) === null,
    { timeout, timeoutMsg: `the main action never became an enabled ${label}` },
  );
}

/** Signs in through the mock's page when signed out, accepting the terms if that has not happened yet. */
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

/** Picks the newest version for the profile and downloads it if it is not installed, so that Play is on. */
async function getPlay() {
  const { newest } = await mockState();
  const trigger = $('main [role="combobox"]');
  if ((await trigger.getAttribute("aria-label")) !== `Version ${newest}`) {
    const list = $('[role="listbox"]');
    await trigger.click();
    if (!(await list.isDisplayed())) {
      await browser.execute(() => document.querySelector<HTMLElement>('main [role="combobox"]')?.focus());
      await browser.keys("Enter");
    }
    const option = list.$(`[role="option"]*=${newest}`);
    await option.waitForDisplayed({ timeout: 20_000 });
    await option.click();
    if (await list.isDisplayed()) {
      await browser.execute((element) => (element as unknown as HTMLElement).focus(), await option);
      await browser.keys("Enter");
    }
    await list.waitForDisplayed({ reverse: true, timeout: 5_000 });
  }
  if (!existsSync(path.join(dataDir, "versions", newest))) {
    await waitForAction("Download");
    await mainAction().click();
  }
  await waitForAction("Play", 60_000);
}

/** Points the app's game client at fake_game. A rename, so a launch never finds the link missing. */
function useFakeGame() {
  const next = `${gameClient}.next`;
  rmSync(next, { force: true });
  symlinkSync(fakeGame, next);
  renameSync(next, gameClient);
}

/** Processes started for this run's data folder, whose path every launch passes in its arguments. */
const thisRunsGames = () =>
  spawnSync("pgrep", ["-f", "--", dataDir], { encoding: "utf8" }).stdout.split("\n").filter(Boolean).map(Number);

describe("Import: a world and a pack through the Import button", () => {
  let profilesBefore = "";
  // The second profile's data folder, once there is one.
  let added = "";
  let failed = false;
  // The two worlds in the order first drawn, and the pack.
  let kept = "";
  let doomed = "";
  let pack = "";
  // The folder a test has made unwritable, and its mode before.
  let locked: { folder: string; mode: number } | null = null;

  const unlock = () => {
    if (locked) chmodSync(locked.folder, locked.mode);
    locked = null;
  };

  // Alone, this spec signs in and downloads the version the stand-in game plays.
  before(async function () {
    this.timeout(150_000);
    expect(mockUrl).toMatch(/^http:\/\/localhost:\d+$/);
    for (const value of [dataDir, gameClient, fakeGame, pickFiles]) expect(value).not.toBe("");
    picks();
    expect(appReadsPickList()).toBe(true);

    fixtures = realpathSync(mkdtempSync(path.join(os.tmpdir(), "bmac-e2e-content-")));
    worldFile = zip("world.mcworld", { "levelname.txt": WORLD, "level.dat": "e2e" });
    const header = { name: PACK, description: "e2e", uuid: randomUUID(), version: [1, 0, 0] };
    packFile = zip("pack.mcpack", {
      "manifest.json": JSON.stringify({
        format_version: 2,
        header,
        modules: [{ type: "resources", uuid: randomUUID(), version: [1, 0, 0] }],
      }),
      "pack_icon.png": Buffer.from(PIXEL, "base64"),
    });
    otherFile = zip("notes.mcworld", { "notes.txt": "neither a world nor a pack" });

    const first = $('nav[aria-label="Library"] [role="group"] button');
    await first.waitForClickable({ timeout: 20_000 });
    await first.click();
    await expect($("main h1")).toHaveText("Default");
    await signInIfNeeded();
    useFakeGame();
    await getPlay();
    expect(thisRunsGames()).toEqual([]);

    contentBefore = contentOnDisk();
    foldersBefore = folders();
    listsBefore = await lists();
    profilesBefore = readFileSync(profilesFile(), "utf8");
  });

  afterEach(function () {
    if (this.currentTest?.state === "failed") failed = true;
  });

  after(async () => {
    unlock();
    useFakeGame();
    // A game a failed test left running would outlive the run.
    for (const pid of thisRunsGames()) {
      try {
        process.kill(pid, "SIGKILL");
      } catch (error) {
        // Already gone between the lookup and the kill.
        if ((error as NodeJS.ErrnoException).code !== "ESRCH") throw error;
      }
    }
    // library.e2e.ts starts from what this spec leaves, a failed run included.
    await restorePickList();
    if (profilesBefore) writeFileSync(profilesFile(), profilesBefore);
    if (added) rmSync(added, { recursive: true, force: true });
    removeImported();
    if (fixtures) rmSync(fixtures, { recursive: true, force: true });
    // A failed test can leave a dialog, a menu or a profile that is gone on screen.
    if (failed) await reloadPage();
  });

  it("content: offers Import beside the tabs, on and with no line", async () => {
    await expectImport(idle);
    expect(listsBefore.worlds).not.toContain(WORLD);
    expect(listsBefore.resourcePacks.map((pack) => pack.name)).not.toContain(PACK);
    await still();
  });

  it("content: imports a world, switches to Worlds and lists it", async () => {
    await showTab("Resource packs");
    picks(worldFile);
    await runImport();
    await browser.waitUntil(async () => (await selectedTab()) === "Worlds", {
      timeout: 10_000,
      timeoutMsg: "the tab never switched to Worlds",
    });
    await browser.waitUntil(async () => (await panel()).worlds.includes(WORLD), {
      timeout: 10_000,
      timeoutMsg: `the Worlds tab never listed ${WORLD}`,
    });
    expect((await panel()).worlds).toEqual(withImports().worlds);
    expect(worldsOnDisk()).toEqual([WORLD]);
    await expectImport(idle);
    await still();
  });

  it("content: imports a pack, switches to Resource packs and draws its icon", async () => {
    expect(await selectedTab()).toBe("Worlds");
    picks(packFile);
    await runImport();
    await browser.waitUntil(async () => (await selectedTab()) === "Resource packs", {
      timeout: 10_000,
      timeoutMsg: "the tab never switched to Resource packs",
    });
    await browser.waitUntil(
      async () => (await panel()).packs.some((pack) => pack.name === PACK && pack.image?.width === 1),
      { timeout: 10_000, timeoutMsg: `the Resource packs tab never drew ${PACK} and its icon` },
    );
    expect((await panel()).packs).toEqual(withImports().resourcePacks);
    expect(entries(gameFolder("resource_packs"))).toHaveLength(1);
    await expectImport(idle);
    await still();
  });

  it("content: says a file isn't a world or pack and leaves the lists as they were", async () => {
    const onDisk = contentOnDisk();
    picks(otherFile);
    await runImport();
    await expectImport({ ...idle, lines: [NOT_CONTENT], described: NOT_CONTENT });
    // Nothing was added, so the tab stays.
    expect(await selectedTab()).toBe("Resource packs");
    expect(contentOnDisk()).toEqual(onDisk);
    expect(await lists()).toEqual(withImports());
    await expectImport({ ...idle, lines: [NOT_CONTENT], described: NOT_CONTENT });
    await still();
  });

  it("content: a cancel takes the line away and changes nothing else", async () => {
    const onDisk = contentOnDisk();
    picks();
    await runImport();
    await expectImport(idle);
    expect(await selectedTab()).toBe("Worlds");
    expect(contentOnDisk()).toEqual(onDisk);
    expect(await lists()).toEqual(withImports());
  });

  it("content: a cancel with no line showing changes nothing", async () => {
    const onDisk = contentOnDisk();
    await showTab("Add-ons");
    picks();
    await runImport();
    await expectImport(idle);
    expect(await selectedTab()).toBe("Add-ons");
    expect(contentOnDisk()).toEqual(onDisk);
    expect(await lists()).toEqual(withImports());
    await still();
  });

  it("content: keeps Import off while the profile's game plays", async () => {
    await mainAction().click();
    await waitForAction("Stop");
    expect(thisRunsGames()).toHaveLength(1);
    await expectImport({ ...idle, off: true });
    await still();
  });

  it("content: pressing Import while the game plays says to stop it and imports nothing", async () => {
    const onDisk = contentOnDisk();
    // A list that would add a second world, were it read.
    picks(worldFile);
    await importButton().click();
    await expectImport({ off: true, busy: false, lines: [PLAYING], described: PLAYING });
    // Long enough for an import of a file this small to have landed.
    await browser.pause(2_000);
    await expectImport({ off: true, busy: false, lines: [PLAYING], described: PLAYING });
    expect(contentOnDisk()).toEqual(onDisk);
    expect(await lists()).toEqual(withImports());
    await still();
  });

  it("content: after Stop the line goes and Import works again", async () => {
    picks(otherFile);
    await mainAction().click();
    await waitForAction("Play");
    await browser.waitUntil(() => thisRunsGames().length === 0, {
      timeout: 10_000,
      timeoutMsg: "the game was still running after Stop",
    });
    await expectImport(idle);
    // Only an import that reached the backend can answer with this line.
    await runImport();
    await expectImport({ ...idle, lines: [NOT_CONTENT], described: NOT_CONTENT });
    picks();
    await runImport();
    await expectImport(idle);
    expect(await lists()).toEqual(withImports());
    await still();
  });

  it("content: two worlds share a name, and a second profile holds the same ids", async function () {
    this.timeout(150_000);
    const first = await rowIds("world");
    expect(first).toHaveLength(1);
    picks(worldFile);
    await runImport();
    await browser.waitUntil(async () => (await rowIds("world")).length === 2, { timeout: 10_000 });
    expect((await panel()).worlds).toEqual([WORLD, WORLD]);
    [kept, doomed] = await rowIds("world");
    const packs = entries(gameFolder("resource_packs"));
    expect(packs).toHaveLength(1);
    pack = packs[0];

    await $('nav[aria-label="Library"]').$("button=New profile").click();
    const sheet = $('[role="dialog"]');
    await sheet.waitForDisplayed({ timeout: 10_000 });
    await sheet.$("input").setValue(COPY);
    await sheet.$('button[type="submit"]').click();
    await sheet.waitForDisplayed({ reverse: true, timeout: 10_000 });
    await expect($("main h1")).toHaveText(COPY);
    added = profileDir(COPY);
    cpSync(path.join(profileDir(), "games"), path.join(added, "games"), { recursive: true });
    for (const item of [itemPath("world", kept), itemPath("world", doomed), itemPath("resource_pack", pack)]) {
      expect(tree(path.join(profileDir(COPY), item))).toEqual(tree(path.join(profileDir(), item)));
    }
    // Its lists load on selection, so the copies show after leaving it and coming back.
    await selectProfile("Default");
    await selectProfile(COPY);
    expect((await lists()).worlds).toEqual([WORLD, WORLD]);
    expect((await loaded("Resource packs")).packs.map((each) => each.name)).toEqual([PACK]);
    await selectProfile("Default");
    expect((await loaded("Worlds")).worlds).toEqual([WORLD, WORLD]);
    expect(await rowIds("world")).toEqual([kept, doomed]);
    await still();
  });

  it("content: a world row's menu holds Delete alone", async () => {
    await openMenu(rowButton(WORLD, "world", doomed));
    expect(await menuItems()).toEqual(deleteOn);
    await still();
  });

  it("content: Delete asks in the task's words and no others", async () => {
    await chooseDelete();
    expect(await dialogText()).toEqual({
      title: `Delete ${WORLD}?`,
      buttons: ["Cancel", "Delete"],
      all: `Delete ${WORLD}?CancelDelete`,
    });
    await still();
  });

  it("content: Cancel deletes nothing and returns to the menu button", async () => {
    const before = tree(profileDir());
    await answer("Cancel");
    await expectFocus(`world/${doomed}`);
    // Long enough for a delete to have landed.
    await browser.pause(1_000);
    expect(tree(profileDir())).toEqual(before);
    expect(await rowIds("world")).toEqual([kept, doomed]);
  });

  it("content: Escape deletes nothing and returns to the menu button", async () => {
    const before = tree(profileDir());
    await openMenu(rowButton(WORLD, "world", doomed));
    await chooseDelete();
    await browser.keys("Escape");
    await gone('[role="alertdialog"]');
    await expectFocus(`world/${doomed}`);
    await browser.pause(1_000);
    expect(tree(profileDir())).toEqual(before);
    expect(await rowIds("world")).toEqual([kept, doomed]);
    await still();
  });

  it("content: deletes one of two worlds with the same name, and only its folder", async () => {
    const before = tree(profileDir());
    const copy = tree(profileDir(COPY));
    await openMenu(rowButton(WORLD, "world", doomed));
    await chooseDelete();
    await answer("Delete");
    await browser.waitUntil(async () => (await rowIds("world")).length === 1, { timeout: 10_000 });
    expect(await rowIds("world")).toEqual([kept]);
    await expectFocus(`world/${kept}`);
    await browser.waitUntil(() => !existsSync(path.join(profileDir(), itemPath("world", doomed))), {
      timeout: 10_000,
    });
    expect(tree(profileDir())).toEqual(less(before, itemPath("world", doomed)));
    expect(tree(profileDir(COPY))).toEqual(copy);
    expect((await importState()).lines).toEqual([]);
    await still();
  });

  it("content: deletes the pack and only its folder", async () => {
    await loaded("Resource packs");
    const before = tree(profileDir());
    const copy = tree(profileDir(COPY));
    await openMenu(rowButton(PACK, "resource_pack", pack));
    expect(await menuItems()).toEqual(deleteOn);
    await chooseDelete();
    expect((await dialogText()).all).toBe(`Delete ${PACK}?CancelDelete`);
    await answer("Delete");
    await browser.waitUntil(async () => (await panel()).empty === emptyLine["Resource packs"], { timeout: 10_000 });
    await expectFocus("tab Resource packs");
    expect(tree(profileDir())).toEqual(less(before, itemPath("resource_pack", pack)));
    expect(tree(profileDir(COPY))).toEqual(copy);
    await still();
  });

  it("content: the second profile still lists everything", async () => {
    await selectProfile(COPY);
    expect((await loaded("Resource packs")).packs.map((each) => each.name)).toEqual([PACK]);
    expect((await loaded("Worlds")).worlds).toEqual([WORLD, WORLD]);
    expect((await rowIds("world")).sort()).toEqual([kept, doomed].sort());
    await still();
  });

  it("content: keeps Delete off while an import runs", async () => {
    await selectProfile("Default");
    expect((await loaded("Worlds")).worlds).toEqual([WORLD]);
    const before = tree(profileDir());
    holdNextImport();
    await importButton().click();
    await browser.waitUntil(async () => (await importState()).busy, { timeout: 10_000 });
    await openMenu(rowButton(WORLD, "world", kept));
    expect(await menuItems()).toEqual([{ label: "Delete", reason: null, off: true }]);
    await chooseOffDelete();
    expect((await importState()).busy).toBe(true);
    expect(tree(profileDir())).toEqual(before);
    // The app can open the list after the first try, or sleep through one, so tries go on until the import ends.
    let releases = 0;
    await browser.waitUntil(
      async () => {
        if (await releaseImport()) releases += 1;
        return !(await importState()).busy;
      },
      { timeout: 20_000, interval: 250, timeoutMsg: "the held import never ended" },
    );
    expect(releases).toBeGreaterThan(0);
    if (releases > 1) console.log(`the held import took ${releases} releases`);
    await restorePickList();
    await browser.waitUntil(async () => isDeepStrictEqual(await menuItems(), deleteOn), { timeout: 10_000 });
    await closeMenu();
    expect(tree(profileDir())).toEqual(before);
    await expectImport(idle);
  });

  it("content: a delete that fails says so and keeps the row", async () => {
    const before = tree(profileDir());
    const folder = gameFolder("minecraftWorlds");
    locked = { folder, mode: statSync(folder).mode & 0o7777 };
    chmodSync(folder, 0o500);
    try {
      await openMenu(rowButton(WORLD, "world", kept));
      await chooseDelete();
      await answer("Delete");
      await browser.waitUntil(async () => (await importState()).lines.includes(COULD_NOT_DELETE), {
        timeout: 10_000,
        timeoutMsg: `${COULD_NOT_DELETE} never showed`,
      });
      expect((await importState()).lines).toEqual([COULD_NOT_DELETE]);
      expect(await rowIds("world")).toEqual([kept]);
      await expectFocus(`world/${kept}`);
    } finally {
      unlock();
    }
    expect(tree(profileDir())).toEqual(before);
    await still();
  });

  it("content: keeps Delete off while the game plays, saying to stop it", async () => {
    await mainAction().click();
    await waitForAction("Stop");
    expect(thisRunsGames()).toHaveLength(1);
    await openMenu(rowButton(WORLD, "world", kept));
    expect(await menuItems()).toEqual([{ label: "Delete", reason: NO_DELETE_WHILE_PLAYING, off: true }]);
    await still();
  });

  it("content: choosing Delete while the game plays deletes nothing", async () => {
    const before = tree(path.join(profileDir(), "games"));
    await chooseOffDelete();
    expect(tree(path.join(profileDir(), "games"))).toEqual(before);
    expect(await rowIds("world")).toEqual([kept]);
    await closeMenu();
  });

  it("content: after Stop it deletes the last world, and the tab shows No worlds yet", async () => {
    await mainAction().click();
    await waitForAction("Play");
    await browser.waitUntil(() => thisRunsGames().length === 0, {
      timeout: 10_000,
      timeoutMsg: "the game was still running after Stop",
    });
    const before = tree(profileDir());
    const copy = tree(profileDir(COPY));
    await openMenu(rowButton(WORLD, "world", kept));
    expect(await menuItems()).toEqual(deleteOn);
    await chooseDelete();
    await answer("Delete");
    await browser.waitUntil(async () => (await panel()).empty === "No worlds yet", { timeout: 10_000 });
    await expectFocus("tab Worlds");
    expect(tree(profileDir())).toEqual(less(before, itemPath("world", kept)));
    expect(tree(profileDir(COPY))).toEqual(copy);
    // The failed delete's line goes with the next one.
    await expectImport(idle);
    await still();
  });

  it("content: removes the second profile", async () => {
    await selectProfile(COPY);
    await openMenu('main button[aria-label="Profile options"]');
    await browser.execute(() => {
      const items = [...document.querySelectorAll<HTMLElement>('[role="menu"] [role="menuitem"]')];
      items.find((item) => item.textContent === "Delete")!.focus();
    });
    await browser.keys("Enter");
    await shown('[role="alertdialog"]');
    await answer("Delete");
    await expect($("main h1")).toHaveText("Default");
    const profiles = (text: string) => (JSON.parse(text) as { profiles: unknown[] }).profiles;
    expect(profiles(readFileSync(profilesFile(), "utf8"))).toEqual(profiles(profilesBefore));
    // The id the second profile used goes back too, so the next profile made gets the one it would have.
    writeFileSync(profilesFile(), profilesBefore);
    rmSync(added, { recursive: true, force: true });
    await still();
  });

  it("content: leaves the lists and the data folder as it found them", async () => {
    removeImported();
    expect(contentOnDisk()).toEqual(contentBefore);
    expect(folders().sort()).toEqual([...foldersBefore].sort());
    // A refused file loads the lists again, and the cancel after it takes its line away.
    picks(otherFile);
    await runImport();
    picks();
    await runImport();
    await expectImport(idle);
    expect(await lists()).toEqual(listsBefore);
    await still();
  });

  it("content: sent nothing to another host and left the Keychain unchanged", async () => {
    const state = await mockState();
    expect(state.foreign).toEqual([]);
    const resources = await browser.execute(() =>
      performance.getEntriesByType("resource").map((entry) => entry.name),
    );
    expect(resources.filter((name) => /^https?:/i.test(name) && !name.startsWith(`${mockUrl}/`))).toEqual([]);
    const before = process.env.BMAC_E2E_KEYCHAIN_BEFORE;
    if (before === UNREADABLE) throw new Error(UNREADABLE);
    // A boolean, so a failure prints neither state.
    expect(keychainState() === before).toBe(true);
  });
});
