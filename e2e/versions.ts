import { createHash } from "node:crypto";
import {
  existsSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  readlinkSync,
  realpathSync,
  renameSync,
  writeFileSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import { browser, $, expect } from "@wdio/globals";
import { reloadPage } from "./windowBlur";
import { dataDir } from "./windowSize";

export const versionsDir = () => path.join(dataDir, "versions");
export const versionDir = (name: string) => path.join(versionsDir(), name);

/** The versions this process made up, which are the only ones a spec may delete. */
const made = new Set<string>();

/** Throws unless the data folder is the temporary one wdio.conf.ts makes for a run. */
export function requireTemporaryData() {
  const prefix = path.join(realpathSync(os.tmpdir()), "bmac-e2e-");
  if (!dataDir.startsWith(prefix) || realpathSync(dataDir) !== dataDir) {
    throw new Error("the data folder is not this run's temporary one, so nothing is deleted");
  }
}

/** Makes a folder that passes for an installed version. Refuses one that is already there. */
export function makeVersion(name: string) {
  requireTemporaryData();
  if (existsSync(versionDir(name))) throw new Error(`versions/${name} is already there, so it is not this spec's`);
  mkdirSync(path.join(versionDir(name), "lib/arm64-v8a"), { recursive: true });
  made.add(name);
  writeFileSync(path.join(versionDir(name), "AndroidManifest.xml"), `made-up manifest of ${name}`);
  writeFileSync(path.join(versionDir(name), "lib/arm64-v8a/libminecraftpe.so"), `made-up library of ${name}`);
}

/**
 * Counts `name`, which the app is about to import from a made-up folder, among the versions this process made. Refuses
 * one that is already there.
 */
export function claimVersion(name: string) {
  requireTemporaryData();
  if (existsSync(versionDir(name))) throw new Error(`versions/${name} is already there, so it is not this spec's`);
  made.add(name);
}

/**
 * Takes the made-up versions that are left off the installed list, for the later specs. It moves them aside, inside the
 * data folder, which wdio.conf.ts removes after the run.
 */
export function setAsideMadeVersions() {
  requireTemporaryData();
  const aside = path.join(dataDir, "e2e-versions-aside");
  mkdirSync(aside, { recursive: true });
  for (const name of made) {
    if (existsSync(versionDir(name))) renameSync(versionDir(name), path.join(aside, `${name}-${process.pid}`));
  }
}

/** Every file and link under `folder`, by path, with what it holds. */
export function snapshot(folder: string): Record<string, string> {
  const found: Record<string, string> = {};
  const walk = (at: string, under: string) => {
    const stat = lstatSync(at);
    if (stat.isSymbolicLink()) found[under] = `link ${readlinkSync(at)}`;
    else if (stat.isDirectory()) {
      found[`${under}/`] = "folder";
      for (const entry of readdirSync(at).sort()) walk(path.join(at, entry), `${under}/${entry}`);
    } else found[under] = createHash("sha256").update(readFileSync(at)).digest("hex");
  };
  walk(folder, ".");
  return found;
}

export type Row = { name: string; label: string; off: boolean; busy: boolean; reason: string | null };

/**
 * The rows under "Game versions" as drawn, none when the section has no list, or null when Settings shows no such
 * section.
 */
export const rows = () =>
  browser.execute(() => {
    const heading = [...document.querySelectorAll("main h2")].find((h2) => h2.textContent === "Game versions");
    if (!heading) return null;
    return [...heading.closest("section")!.querySelectorAll("ul > li")].map((row) => {
      const button = row.querySelector("button")!;
      const reason = button.getAttribute("aria-describedby");
      return {
        name: row.querySelector("span[title]")?.textContent ?? "",
        label: button.getAttribute("aria-label") ?? "",
        off: button.getAttribute("aria-disabled") === "true",
        busy: button.getAttribute("aria-busy") === "true",
        reason: reason ? (document.getElementById(reason)?.textContent ?? null) : null,
      };
    });
  }) as Promise<Row[] | null>;

export const idle = (name: string): Row => ({ name, label: `Delete ${name}`, off: false, busy: false, reason: null });

export async function expectRows(wanted: Row[] | null) {
  let last: Row[] | null = null;
  await browser
    .waitUntil(
      async () => {
        last = await rows();
        return isDeepStrictEqual(last, wanted);
      },
      { timeout: 15_000 },
    )
    .catch(() => undefined);
  expect(last).toEqual(wanted);
}

/** Waits for the "Game versions" section to have loaded with its Import button and no list. */
export async function expectNoList() {
  const drawn = () =>
    browser.execute(() => {
      const heading = [...document.querySelectorAll("main h2")].find((h2) => h2.textContent === "Game versions");
      const section = heading?.closest("section");
      if (!section) return null;
      return {
        buttons: [...section.querySelectorAll("button")].map((button) => button.textContent),
        lists: section.querySelectorAll("ul").length,
        loading: section.querySelectorAll('[role="status"]').length,
      };
    });
  const wanted = { buttons: ["Import"], lists: 0, loading: 0 };
  let last: unknown = null;
  await browser
    .waitUntil(async () => isDeepStrictEqual((last = await drawn()), wanted), { timeout: 15_000 })
    .catch(() => undefined);
  expect(last).toEqual(wanted);
}

export const alerts = () =>
  browser.execute(() => [...document.querySelectorAll('main [role="alert"]')].map((alert) => alert.textContent ?? ""));

/** The focused element as `TAG name`. */
const focused = () =>
  browser.execute(() => {
    const element = document.activeElement;
    return element ? `${element.tagName} ${element.getAttribute("aria-label") ?? element.textContent}` : "nothing";
  });

export async function expectFocus(wanted: string) {
  let last = "";
  await browser
    .waitUntil(async () => (last = await focused()) === wanted, { timeout: 10_000 })
    .catch(() => undefined);
  expect(last).toBe(wanted);
}

export const headingFocus = "H1 Settings";
export const buttonFocus = (name: string) => `BUTTON Delete ${name}`;

export async function openSettings() {
  const settings = $('nav[aria-label="Library"]').$("button=Settings");
  await settings.waitForClickable({ timeout: 20_000 });
  await settings.click();
  await expect($("main h1")).toHaveText("Settings");
}

/** Reloads the page, which reads the installed versions and the profiles again, and opens Settings. */
export async function reloadToSettings() {
  await reloadPage();
  await openSettings();
}

export const dialog = () => $('[role="alertdialog"]');

export const focusDelete = (name: string) =>
  browser.execute(
    (label) => document.querySelector<HTMLElement>(`main button[aria-label="${label}"]`)?.focus(),
    `Delete ${name}`,
  );

export const deleteButton = (name: string) => $(`main button[aria-label="Delete ${name}"]`);

/**
 * Presses `name`'s Delete, with focus on it as a keyboard would have it, and waits for the confirmation. A click, as
 * this WebDriver's Enter does not press a button.
 */
export async function askToDelete(name: string) {
  await focusDelete(name);
  await expectFocus(buttonFocus(name));
  await deleteButton(name).click();
  await dialog().waitForDisplayed({ timeout: 10_000 });
  await expect(dialog().$("h2")).toHaveText(`Delete ${name}?`);
}

/** Confirms the open dialog, which must name one of this spec's own versions in this run's temporary folder. */
export async function confirmDelete(name: string) {
  requireTemporaryData();
  if (!made.has(name)) throw new Error(`${name} is not a version this spec made, so it is not deleted`);
  await expect(dialog().$("h2")).toHaveText(`Delete ${name}?`);
  await dialog().$("button=Delete").click();
}

export async function expectDialogGone() {
  await dialog().waitForExist({ reverse: true, timeout: 10_000 });
}

export async function screenshot(name: string, task = "T-139") {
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
    .catch(() => console.log(`versions: the screen was still animating for ${name}`));
  const folder = path.join(import.meta.dirname, "screenshots");
  mkdirSync(folder, { recursive: true });
  await browser.saveScreenshot(path.join(folder, `${task}-e2e-${name}.png`));
}
