import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import { browser, $, expect } from "@wdio/globals";
import { expectHeaderFits } from "../header";
import { keychainState, UNREADABLE } from "../keychain";

// Set by wdio.conf.ts, which starts the mock (crates/launcher-core/examples/mock_google.rs) and the data folder.
const mockUrl = process.env.BMAC_E2E_MOCK_URL ?? "";
const dataDir = process.env.BMAC_E2E_DATA_DIR ?? "";

// As long as a name may be.
const RENAMED = "Second run of the long winter survival 2";

type MockState = { requests: string[]; foreign: string[]; newest: string };

async function mockState(): Promise<MockState> {
  const response = await fetch(`${mockUrl}/__mock/state`);
  return (await response.json()) as MockState;
}

type StoredProfile = { id: string; name: string; version: string | null };

/** The profiles as `profiles.json` holds them, in creation order. */
function storedProfiles(): StoredProfile[] {
  return (JSON.parse(readFileSync(path.join(dataDir, "profiles.json"), "utf8")) as { profiles: StoredProfile[] })
    .profiles;
}

type SidebarProfile = { name: string; line: string; selected: boolean };

/** The sidebar's profiles as drawn: each one's name, its second line and whether it is the selected one. */
const sidebar = () =>
  browser.execute(() =>
    [...document.querySelectorAll('nav[aria-label="Library"] [role="group"] button')].map((button) => ({
      name: document.getElementById(button.getAttribute("aria-labelledby") ?? "")?.textContent ?? "",
      line: document.getElementById(button.getAttribute("aria-describedby") ?? "")?.textContent ?? "",
      selected: button.getAttribute("aria-current") === "page",
    })),
  );

// One line per profile, so the comparison doesn't depend on the order the driver returns an object's keys in.
const rows = (profiles: SidebarProfile[]) =>
  profiles.map(({ name, line, selected }) => `${name} | ${line}${selected ? " | selected" : ""}`);

/** Waits until the sidebar draws exactly `wanted`, in that order. */
async function expectSidebar(wanted: SidebarProfile[]) {
  let last: string[] = [];
  try {
    await browser.waitUntil(
      async () => {
        last = rows(await sidebar());
        return JSON.stringify(last) === JSON.stringify(rows(wanted));
      },
      { timeout: 10_000 },
    );
  } catch {
    throw new Error(`the sidebar shows ${JSON.stringify(last)}, not ${JSON.stringify(rows(wanted))}`);
  }
}

const mainAction = () => $("main button[data-main-action]");
const versionTrigger = () => $('main [role="combobox"]');
const optionsButton = () => $('main button[aria-label="Profile options"]');
const account = () => $('button[aria-label="Account"]');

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

/** Waits until the header's main action reads `label`, enabled. */
async function waitForAction(label: string, timeout = 30_000) {
  try {
    await browser.waitUntil(
      () =>
        browser.execute((wanted) => {
          const button = document.querySelector("main button[data-main-action]");
          return button?.textContent === wanted && !button.hasAttribute("aria-disabled");
        }, label),
      { timeout },
    );
  } catch {
    throw new Error(`the main action never became an enabled ${label}; it shows ${await actionNow()}`);
  }
}

/** Waits until nothing on screen is still animating, so a screenshot shows the settled screen. */
const still = () =>
  browser.waitUntil(() => browser.execute(() => document.getAnimations().length === 0), {
    timeout: 5_000,
    timeoutMsg: "the screen was still animating after 5 s",
  });

/** Waits until `selector` and everything around it is fully opaque: a dialog or menu has finished fading in. */
const shown = (selector: string) =>
  browser.waitUntil(() =>
    browser.execute((target) => {
      let node: Element | null = document.querySelector(target);
      if (!node) return false;
      for (; node; node = node.parentElement) if (getComputedStyle(node).opacity !== "1") return false;
      return true;
    }, selector),
    { timeout: 5_000, timeoutMsg: `${selector} never finished fading in` },
  );

// Radix opens a Select or a menu on pointerdown. Where a WebDriver click doesn't, Enter on the focused trigger does.
async function open(trigger: string, opened: string) {
  const target = $(opened);
  await $(trigger).click();
  if (!(await target.isDisplayed())) {
    await browser.execute((selector) => document.querySelector<HTMLElement>(selector)?.focus(), trigger);
    await browser.keys("Enter");
  }
  await target.waitForDisplayed({ timeout: 5_000 });
  await shown(opened);
  return target;
}

type ChainablePromiseElement = ReturnType<typeof $>;

// A menu item or option picked by a click, or by Enter on it where the click doesn't land.
async function pick(item: ChainablePromiseElement, gone: string) {
  await item.click();
  if (await $(gone).isDisplayed()) {
    // Awaited, since `execute` sends the page an element but not a promise of one.
    await browser.execute((element) => (element as unknown as HTMLElement).focus(), await item);
    await browser.keys("Enter");
  }
  await $(gone).waitForDisplayed({ reverse: true, timeout: 5_000 });
}

async function openOptions() {
  return open('main button[aria-label="Profile options"]', '[role="menu"]');
}

/** The options menu's item `label`, and the reason it is off, if it is. */
async function menuItem(label: string): Promise<{ disabled: boolean; reason: string | null }> {
  return browser.execute((wanted) => {
    const item = [...document.querySelectorAll('[role="menu"] [role="menuitem"]')].find(
      (node) => document.getElementById(node.getAttribute("aria-labelledby") ?? "")?.textContent === wanted,
    );
    if (!item) throw new Error(`no menu item ${wanted}`);
    const reason = item.getAttribute("aria-describedby");
    return {
      disabled: item.hasAttribute("data-disabled"),
      reason: reason ? (document.getElementById(reason)?.textContent ?? null) : null,
    };
  }, label);
}

const menuItemElement = (label: string) => $(`[role="menu"]`).$(`[role="menuitem"]*=${label}`);

/**
 * Opens the New profile sheet and types `name`, checking that the sheet offers `version` first, with no download, and
 * that its button says Create. The caller presses it.
 */
async function fillNewProfile(name: string, version: string) {
  await $('nav[aria-label="Library"]').$("button=New profile").click();
  const sheet = $('[role="dialog"]');
  await sheet.waitForDisplayed({ timeout: 5_000 });
  await expect(sheet.$("h2")).toHaveText("New profile");
  const field = sheet.$('input[placeholder="Profile name"]');
  await expect(field).toBeFocused();
  // The newest installed version, the only one bmac lists, is the sheet's first choice: no download goes with it.
  await expect(sheet.$('[role="combobox"]')).toHaveAttribute("aria-label", `Version ${version}`);
  await expect(sheet).not.toHaveText(expect.stringContaining("Not downloaded"));
  await field.addValue(name);
  await expect(field).toHaveValue(name);
  const create = sheet.$('button[type="submit"]');
  await expect(create).toHaveText("Create");
  await expect(create).not.toHaveAttribute("aria-disabled");
  await shown('[role="dialog"]');
  return { sheet, create };
}

type SeededWorld = { folder: string; name: string; icon: Buffer | null };

/** A picture drawn by the webview itself, so the repo holds no image. */
async function makeImage(type: "image/jpeg" | "image/png", sky: string, ground: string): Promise<Buffer> {
  const url = await browser.execute(
    (format, top, bottom) => {
      const canvas = document.createElement("canvas");
      canvas.width = 320;
      canvas.height = 180;
      const context = canvas.getContext("2d")!;
      context.fillStyle = top;
      context.fillRect(0, 0, 320, 180);
      context.fillStyle = bottom;
      context.fillRect(0, 100, 320, 80);
      context.fillStyle = "#fff4c2";
      context.fillRect(230, 25, 45, 45);
      return canvas.toDataURL(format);
    },
    type,
    sky,
    ground,
  );
  expect(url.startsWith(`data:${type};base64,`)).toBe(true);
  return Buffer.from(url.slice(url.indexOf(",") + 1), "base64");
}

const profileDataDir = (name: string) => {
  const profile = storedProfiles().find((stored) => stored.name === name);
  if (!profile) throw new Error(`no profile ${name}`);
  return path.join(dataDir, "profile-data", profile.id);
};

// Undoes `seedWorlds`; set while seeded worlds are on disk.
let removeSeeded: (() => void) | undefined;

function seedWorlds(profile: string, worlds: SeededWorld[]) {
  const root = profileDataDir(profile);
  const existed = existsSync(root);
  const folder = path.join(root, "games/com.mojang/minecraftWorlds");
  removeSeeded = () => {
    const created = existed ? worlds.map((world) => path.join(folder, world.folder)) : [root];
    for (const target of created) rmSync(target, { recursive: true, force: true });
    removeSeeded = undefined;
  };
  for (const world of worlds) {
    const target = path.join(folder, world.folder);
    mkdirSync(target, { recursive: true });
    writeFileSync(path.join(target, "levelname.txt"), world.name);
    writeFileSync(path.join(target, "level.dat"), "e2e");
    if (world.icon) writeFileSync(path.join(target, "world_icon.jpeg"), world.icon);
  }
}

async function selectProfile(name: string) {
  await $('nav[aria-label="Library"] [role="group"]').$(`button*=${name}`).click();
  await expect($("main h1")).toHaveText(name);
}

type WorldRow = {
  name: string;
  tile: boolean;
  image: { type: string; width: number; height: number; alt: string | null; opacity: number } | null;
};

/** The Worlds table's rows as drawn, by world name. */
const worldRows = () =>
  browser.execute(() =>
    [...document.querySelectorAll("main table tbody tr")]
      .map((row) => {
        const tile = row.querySelector('[data-testid="world-tile"]');
        const image = tile?.querySelector("img");
        return {
          name: row.querySelector("th span[title]")?.textContent ?? "",
          tile: (tile?.querySelector("svg")?.getBoundingClientRect().width ?? 0) > 0,
          image: image
            ? {
                type: image.src.slice(0, image.src.indexOf(";")),
                width: image.naturalWidth,
                height: image.naturalHeight,
                alt: image.getAttribute("alt"),
                // Rounded, as WebKit can report a finished fade as 0.999999.
                opacity: Math.round(Number(getComputedStyle(image).opacity) * 100) / 100,
              }
            : null,
        };
      })
      .sort((a, b) => a.name.localeCompare(b.name)),
  ) as Promise<WorldRow[]>;

/**
 * Records the name of every row an image is put in, and the image's source, so an image that fails to decode and
 * leaves again still proves its bytes reached the page.
 */
const watchImages = () =>
  browser.execute(() => {
    const seen: string[] = [];
    const sources: Record<string, string> = {};
    (window as unknown as { imageRows: string[] }).imageRows = seen;
    (window as unknown as { imageSources: Record<string, string> }).imageSources = sources;
    new MutationObserver((records) => {
      for (const record of records) {
        for (const node of record.addedNodes) {
          if (!(node instanceof Element)) continue;
          const images = node.matches("img") ? [node] : [...node.querySelectorAll("img")];
          for (const image of images) {
            const row = image.closest("tr, li") ?? (record.target as Element).closest("tr, li");
            const name = row?.querySelector(row.matches("li") ? "span[title]" : "th span[title]")?.textContent;
            if (name) {
              seen.push(name);
              sources[name] = (image as HTMLImageElement).src;
            }
          }
        }
      }
    }).observe(document.body, { childList: true, subtree: true });
  });

const rowsWithImages = () =>
  browser.execute(() => (window as unknown as { imageRows: string[] }).imageRows);

const imageSources = () =>
  browser.execute(() => (window as unknown as { imageSources: Record<string, string> }).imageSources);

type SeededPack = {
  kind: "behavior_packs" | "resource_packs";
  folder: string;
  manifest: string;
  icon: Buffer | null;
};

const manifest = (name: string, version?: number[]) =>
  JSON.stringify({ format_version: 2, header: { name, uuid: "00000000-0000-4000-8000-000000000000", version } });

// Undone by `removeSeeded`, as `seedWorlds` is.
function seedPacks(profile: string, packs: SeededPack[]) {
  const root = profileDataDir(profile);
  const existed = existsSync(root);
  const folderOf = (pack: SeededPack) => path.join(root, "games/com.mojang", pack.kind, pack.folder);
  removeSeeded = () => {
    const created = existed ? packs.map(folderOf) : [root];
    for (const target of created) rmSync(target, { recursive: true, force: true });
    removeSeeded = undefined;
  };
  for (const pack of packs) {
    const target = folderOf(pack);
    mkdirSync(target, { recursive: true });
    writeFileSync(path.join(target, "manifest.json"), pack.manifest);
    if (pack.icon) writeFileSync(path.join(target, "pack_icon.png"), pack.icon);
  }
}

const activePanel = 'main [role="tabpanel"][data-state="active"]';

async function showTab(label: "Worlds" | "Add-ons" | "Resource packs") {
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

type PackRow = {
  name: string;
  version: string | null;
  tile: boolean;
  image: { width: number; height: number; alt: string | null; opacity: number } | null;
};

/** The shown tab's pack rows as drawn, in the order drawn. */
const packRows = () =>
  browser.execute((panel) =>
    [...document.querySelectorAll(`${panel} li`)].map((row) => {
      const [name, version] = [...row.querySelectorAll(":scope > span[title]")];
      const tile = row.querySelector('[data-testid="pack-tile"]');
      const image = tile?.querySelector("img");
      return {
        name: name?.textContent ?? "",
        version: version?.textContent ?? null,
        tile: (tile?.querySelector("svg")?.getBoundingClientRect().width ?? 0) > 0,
        image: image
          ? {
              width: image.naturalWidth,
              height: image.naturalHeight,
              alt: image.getAttribute("alt"),
              opacity: Math.round(Number(getComputedStyle(image).opacity) * 100) / 100,
            }
          : null,
      };
    }),
  activePanel) as Promise<PackRow[]>;

/** Waits until the shown tab's rows are exactly `wanted`, in that order. */
async function expectPackRows(wanted: PackRow[]) {
  let last: PackRow[] = [];
  try {
    await browser.waitUntil(
      async () => {
        last = await packRows();
        // Not compared as JSON text: the driver returns an object's keys in its own order.
        return isDeepStrictEqual(last, wanted);
      },
      { timeout: 10_000 },
    );
  } catch {
    throw new Error(`the tab shows ${JSON.stringify(last)}, not ${JSON.stringify(wanted)}`);
  }
  await still();
}

const drawnPack = (name: string, version: string | null): PackRow => ({
  name,
  version,
  tile: true,
  image: { width: 320, height: 180, alt: "", opacity: 1 },
});
const tiledPack = (name: string, version: string | null): PackRow => ({ name, version, tile: true, image: null });

/** Waits until the row `name` has been given an image and dropped it again, as for one that does not decode. */
async function waitForDroppedImage(name: string) {
  await browser.waitUntil(
    async () =>
      (await rowsWithImages()).includes(name) && (await packRows()).find((row) => row.name === name)?.image === null,
    { timeout: 10_000, timeoutMsg: `${name}: the image that doesn't decode never arrived and left` },
  );
}

const pngUrl = (bytes: Buffer) => `data:image/png;base64,${bytes.toString("base64")}`;

// Starts as a PNG does, so the backend sends it, and holds nothing a decoder can read.
const brokenPng = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  Buffer.from("not an image".repeat(8)),
]);

async function saveTabScreenshot(file: string) {
  mkdirSync(path.join(import.meta.dirname, "../screenshots"), { recursive: true });
  await browser.saveScreenshot(path.join(import.meta.dirname, "../screenshots", file));
}

describe("The profile library: profiles, the options menu and the account", () => {
  before(() => {
    expect(mockUrl).toMatch(/^http:\/\/localhost:\d+$/);
    expect(dataDir).not.toBe("");
  });

  // After google-download.e2e.ts the newest version is installed and Default holds it; play.e2e.ts left it there.
  it("library: finds Default selected and profiles.json in the data folder", async () => {
    const { newest } = await mockState();
    const first = $('nav[aria-label="Library"] [role="group"] button');
    await first.waitForDisplayed({ timeout: 20_000 });
    await expectSidebar([{ name: "Default", line: newest, selected: true }]);
    await expect($("main h1")).toHaveText("Default");
    expect(existsSync(path.join(dataDir, "profiles.json"))).toBe(true);
    expect(storedProfiles().map(({ name, version }) => ({ name, version }))).toEqual([
      { name: "Default", version: newest },
    ]);
  });

  it("library: choosing the installed version in the picker shows Play, enabled", async function () {
    this.timeout(90_000);
    const { newest } = await mockState();
    const list = await open('main [role="combobox"]', '[role="listbox"]');
    await expect(list).toHaveText(expect.stringContaining("Installed"));
    const option = list.$(`[role="option"]*=${newest}`);
    await option.waitForDisplayed({ timeout: 20_000 });
    await pick(option, '[role="listbox"]');
    await expect(versionTrigger()).toHaveAttribute("aria-label", `Version ${newest}`, { wait: 10_000 });
    // The stand-in client's check finds the version and its launch files in place.
    await waitForAction("Play", 60_000);
    await expect($("main")).not.toHaveText(expect.stringContaining("Not downloaded"));
    await still();
  });

  it("library: the options menu keeps Delete off for the only profile", async () => {
    await openOptions();
    expect(await menuItem("Rename")).toEqual({ disabled: false, reason: null });
    expect(await menuItem("Delete")).toEqual({ disabled: true, reason: "Keep at least one profile" });
  });

  it("library: closes the options menu with Escape, back on its button", async () => {
    await browser.keys("Escape");
    await $('[role="menu"]').waitForDisplayed({ reverse: true });
    await expect(optionsButton()).toBeFocused();
    await still();
  });

  it("library: the New profile sheet offers Create on the installed version", async () => {
    const { newest } = await mockState();
    await fillNewProfile("Survival", newest);
  });

  it("library: creates Survival, which the sidebar adds and selects", async () => {
    const { newest } = await mockState();
    await $('[role="dialog"]').$('button[type="submit"]').click();
    await $('[role="dialog"]').waitForDisplayed({ reverse: true, timeout: 10_000 });
    await expectSidebar([
      { name: "Default", line: newest, selected: false },
      { name: "Survival", line: newest, selected: true },
    ]);
    await expect($("main h1")).toHaveText("Survival");
    await waitForAction("Play", 30_000);
    expect(storedProfiles().map(({ name, version }) => ({ name, version }))).toEqual([
      { name: "Default", version: newest },
      { name: "Survival", version: newest },
    ]);
    await still();
  });

  it("library: creates Second on the installed version", async () => {
    const { newest } = await mockState();
    const { sheet, create } = await fillNewProfile("Second", newest);
    await create.click();
    await sheet.waitForDisplayed({ reverse: true, timeout: 10_000 });
    await expectSidebar([
      { name: "Default", line: newest, selected: false },
      { name: "Survival", line: newest, selected: false },
      { name: "Second", line: newest, selected: true },
    ]);
    await expect($("main h1")).toHaveText("Second");
    await still();
  });

  it("library: the Rename sheet opens with Second's name selected", async () => {
    await openOptions();
    expect(await menuItem("Delete")).toEqual({ disabled: false, reason: null });
    await pick(menuItemElement("Rename"), '[role="menu"]');
    const sheet = $('[role="dialog"]');
    await sheet.waitForDisplayed({ timeout: 5_000 });
    await expect(sheet.$("h2")).toHaveText("Rename profile");
    const field = sheet.$("input");
    await expect(field).toHaveValue("Second");
    await expect(field).toBeFocused();
    const selected = await browser.execute(() => {
      const input = document.activeElement as HTMLInputElement;
      return input.value.slice(input.selectionStart ?? 0, input.selectionEnd ?? 0);
    });
    expect(selected).toBe("Second");
    await shown('[role="dialog"]');
  });

  it("library: renames Second, and the sidebar and header follow", async () => {
    const { newest } = await mockState();
    const sheet = $('[role="dialog"]');
    // The selected name is replaced by what is typed.
    expect([...RENAMED]).toHaveLength(40);
    await browser.keys(RENAMED.split(""));
    await expect(sheet.$("input")).toHaveValue(RENAMED);
    await sheet.$("button=Rename").click();
    await sheet.waitForDisplayed({ reverse: true, timeout: 10_000 });
    await expectSidebar([
      { name: "Default", line: newest, selected: false },
      { name: "Survival", line: newest, selected: false },
      { name: RENAMED, line: newest, selected: true },
    ]);
    await expect($("main h1")).toHaveText(RENAMED);
    await expect(optionsButton()).toBeFocused();
    expect(storedProfiles().map(({ name }) => name)).toEqual(["Default", "Survival", RENAMED]);
    await still();
    await expectHeaderFits("Play, the longest name", ["name", "options", "picker", "action", "tabs"]);
  });

  it("library: Delete asks first, naming the profile", async () => {
    await openOptions();
    await pick(menuItemElement("Delete"), '[role="menu"]');
    const confirm = $('[role="alertdialog"]');
    await confirm.waitForDisplayed({ timeout: 5_000 });
    await expect(confirm.$("h2")).toHaveText(`Delete ${RENAMED}?`);
    await expect(confirm.$("button=Cancel")).toBeDisplayed();
    // Nothing is deleted until Delete is pressed.
    expect(storedProfiles().map(({ name }) => name)).toEqual(["Default", "Survival", RENAMED]);
    await shown('[role="alertdialog"]');
  });

  it("library: deletes it after the confirm, and the sidebar selects the first profile", async () => {
    const { newest } = await mockState();
    const confirm = $('[role="alertdialog"]');
    await confirm.$("button=Delete").click();
    await confirm.waitForDisplayed({ reverse: true, timeout: 10_000 });
    await expectSidebar([
      { name: "Default", line: newest, selected: true },
      { name: "Survival", line: newest, selected: false },
    ]);
    await expect($("main h1")).toHaveText("Default");
    expect(storedProfiles().map(({ name }) => name)).toEqual(["Default", "Survival"]);
    await waitForAction("Play", 30_000);
    await still();
  });

  it("library: a world's JPEG and PNG previews arrive and are drawn in their rows", async () => {
    // Default is selected, so Survival's list is not loaded until it is picked below.
    const jpeg = await makeImage("image/jpeg", "#5aa9e6", "#3f8f3a");
    const png = await makeImage("image/png", "#e6955a", "#7a4a2a");
    seedWorlds("Survival", [
      { folder: "e2e-jpeg", name: "Jpeg preview", icon: jpeg },
      { folder: "e2e-png", name: "Png preview", icon: png },
      // Starts as a JPEG does, so the backend sends it, and holds nothing a decoder can read.
      {
        folder: "e2e-broken",
        name: "Broken preview",
        icon: Buffer.concat([Buffer.from([0xff, 0xd8, 0xff, 0xe0]), Buffer.from("not an image".repeat(8))]),
      },
      { folder: "e2e-none", name: "No preview", icon: null },
    ]);
    await watchImages();
    await selectProfile("Survival");

    const drawn = (type: string) => ({
      tile: true,
      image: { type: `data:image/${type}`, width: 320, height: 180, alt: "", opacity: 1 },
    });
    await browser.waitUntil(
      async () => {
        const rows = await worldRows();
        return rows.filter((row) => row.image?.width && row.image.opacity === 1).length >= 2;
      },
      { timeout: 10_000, timeoutMsg: "the two previews never showed" },
    );
    await still();
    const rows = await worldRows();
    expect(rows.find((row) => row.name === "Jpeg preview")).toEqual({ name: "Jpeg preview", ...drawn("jpeg") });
    expect(rows.find((row) => row.name === "Png preview")).toEqual({ name: "Png preview", ...drawn("png") });
  });

  it("library: a preview that doesn't decode, and a world with none, keep the tile and the name", async () => {
    await browser.waitUntil(
      async () =>
        (await rowsWithImages()).includes("Broken preview") &&
        (await worldRows()).find((row) => row.name === "Broken preview")?.image === null,
      { timeout: 10_000, timeoutMsg: "the image that doesn't decode never arrived and left" },
    );
    await still();
    const rows = await worldRows();
    expect(rows.map((row) => row.name)).toEqual(["Broken preview", "Jpeg preview", "No preview", "Png preview"]);
    for (const name of ["Broken preview", "No preview"]) {
      expect(rows.find((row) => row.name === name)).toEqual({ name, tile: true, image: null });
    }
    expect(await rowsWithImages()).not.toContain("No preview");
    mkdirSync(path.join(import.meta.dirname, "../screenshots"), { recursive: true });
    await browser.saveScreenshot(path.join(import.meta.dirname, "../screenshots/T-107-e2e-worlds-tab.png"));
  });

  it("library: once the seeded worlds are gone, Survival lists none", async () => {
    removeSeeded?.();
    await selectProfile("Default");
    await selectProfile("Survival");
    await expect($("main")).toHaveText(expect.stringContaining("No worlds"), { wait: 10_000 });
    expect(await worldRows()).toEqual([]);
    await selectProfile("Default");
    await waitForAction("Play", 30_000);
    await still();
  });

  // The two kinds share one folder name with different pictures, so an icon asked for under the wrong kind shows.
  let behaviorIcon: Buffer;
  let resourceIcon: Buffer;

  it("library: Add-ons lists the behaviour packs alone, with icon, name and version", async () => {
    // Default is selected, so Survival's lists are not loaded until it is picked below.
    behaviorIcon = await makeImage("image/png", "#5aa9e6", "#3f8f3a");
    resourceIcon = await makeImage("image/png", "#e6955a", "#7a4a2a");
    seedPacks("Survival", [
      {
        kind: "behavior_packs",
        folder: "e2e-shared",
        manifest: manifest("Behaviour drawn", [1, 2, 3]),
        icon: behaviorIcon,
      },
      { kind: "behavior_packs", folder: "e2e-none", manifest: manifest("Behaviour plain"), icon: null },
      {
        kind: "behavior_packs",
        folder: "e2e-broken",
        manifest: manifest("Behaviour broken", [2, 0, 0]),
        icon: brokenPng,
      },
      // A manifest nothing can read: the folder names the pack, and there is no version.
      { kind: "behavior_packs", folder: "e2e-unreadable", manifest: "{ not json", icon: null },
      {
        kind: "resource_packs",
        folder: "e2e-shared",
        manifest: manifest("Resource drawn", [4, 5, 6]),
        icon: resourceIcon,
      },
      { kind: "resource_packs", folder: "e2e-none", manifest: manifest("Resource plain", [7, 0, 0]), icon: null },
      { kind: "resource_packs", folder: "e2e-broken", manifest: manifest("Resource broken"), icon: brokenPng },
    ]);
    await watchImages();
    await selectProfile("Survival");
    await showTab("Add-ons");
    await waitForDroppedImage("Behaviour broken");
    await expectPackRows([
      tiledPack("Behaviour broken", "2.0.0"),
      drawnPack("Behaviour drawn", "1.2.3"),
      tiledPack("Behaviour plain", null),
      tiledPack("e2e-unreadable", null),
    ]);
    const sources = await imageSources();
    // Compared as booleans, so a failure does not print the images.
    expect(sources["Behaviour drawn"] === pngUrl(behaviorIcon)).toBe(true);
    expect(sources["Behaviour broken"] === pngUrl(brokenPng)).toBe(true);
    expect(await rowsWithImages()).not.toContain("Behaviour plain");
    expect(await rowsWithImages()).not.toContain("e2e-unreadable");
    await saveTabScreenshot("T-108-e2e-add-ons-tab.png");
  });

  it("library: Resource packs lists the resource packs alone, keeping the tile where no icon can be drawn", async () => {
    await showTab("Resource packs");
    await waitForDroppedImage("Resource broken");
    await expectPackRows([
      tiledPack("Resource broken", null),
      drawnPack("Resource drawn", "4.5.6"),
      tiledPack("Resource plain", "7.0.0"),
    ]);
    const sources = await imageSources();
    expect(sources["Resource drawn"] === pngUrl(resourceIcon)).toBe(true);
    expect(sources["Resource broken"] === pngUrl(brokenPng)).toBe(true);
    expect(await rowsWithImages()).not.toContain("Resource plain");
    await saveTabScreenshot("T-108-e2e-resource-packs-tab.png");
  });

  it("library: with no packs, Add-ons and Resource packs each say so", async () => {
    removeSeeded?.();
    await selectProfile("Default");
    await selectProfile("Survival");
    for (const [tab, empty] of [
      ["Add-ons", "No add-ons yet"],
      ["Resource packs", "No resource packs yet"],
    ] as const) {
      await showTab(tab);
      await expect($(activePanel)).toHaveText(empty, { wait: 10_000 });
      expect(await packRows()).toEqual([]);
      await still();
    }
    await showTab("Worlds");
    await selectProfile("Default");
    await waitForAction("Play", 30_000);
    await still();
  });

  after(() => removeSeeded?.());

  it("library: the account menu offers Sign out", async () => {
    const menu = await open('button[aria-label="Account"]', '[role="menu"]');
    await expect(menu.$('[role="menuitem"]')).toHaveText("Sign out");
  });

  it("library: Sign out asks first", async () => {
    await pick($('[role="menu"]').$('[role="menuitem"]'), '[role="menu"]');
    const confirm = $('[role="alertdialog"]');
    await confirm.waitForDisplayed({ timeout: 5_000 });
    await expect(confirm.$("h2")).toHaveText("Sign out of Google?");
    await expect(account()).toBeDisplayed();
    await shown('[role="alertdialog"]');
  });

  it("library: signs out through the confirm: Sign in to play in the header, Sign in in the corner", async () => {
    const confirm = $('[role="alertdialog"]');
    await confirm.$("button=Sign out").click();
    await confirm.waitForDisplayed({ reverse: true, timeout: 10_000 });
    const signIn = $('[data-testid="account-slot"]').$("button=Sign in");
    await signIn.waitForDisplayed({ timeout: 20_000 });
    await expect(account()).not.toBeExisting();
    await waitForAction("Sign in to play");
    await still();
    await expectHeaderFits("signed out, a version chosen", ["name", "options", "picker", "action", "line", "tabs"]);
  });

  it("library: sent nothing to another host and left the Keychain unchanged", async () => {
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
