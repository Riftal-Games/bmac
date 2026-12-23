import { readFileSync } from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { sendWindowBlur } from "./windowBlur";

export const dataDir = process.env.BMAC_E2E_DATA_DIR ?? "";

export const DEFAULT_LABEL = "1280 × 720";

export type StoredProfile = {
  id: string;
  name: string;
  version: string | null;
  window: { width: number; height: number } | null;
};

export const profilesText = () => readFileSync(path.join(dataDir, "profiles.json"), "utf8");

const storedProfiles = () => (JSON.parse(profilesText()) as { profiles: StoredProfile[] }).profiles;

export const otherProfiles = (name: string) => storedProfiles().filter((profile) => profile.name !== name);

export function storedProfile(name: string): StoredProfile {
  const found = storedProfiles().find((profile) => profile.name === name);
  if (!found) throw new Error(`profiles.json holds no profile ${name}`);
  return found;
}

/** The pid of the app wdio.conf.ts quit for the relaunch. */
export const quitPidFile = () => path.join(dataDir, "e2e-quit-pid");

/** What the run before the relaunch leaves for the run after it. */
export const handover = () => path.join(dataDir, "e2e-window-size.json");
export type Handover = { label: string; window: { width: number; height: number } };

export const optionsButton = () => $('main button[aria-label="Profile options"]');
export const sheet = () => $('[role="dialog"]');

export async function selectProfile(name: string) {
  const button = $('nav[aria-label="Library"] [role="group"]').$(`button*=${name}`);
  await button.waitForDisplayed({ timeout: 20_000 });
  await button.click();
  await expect($("main h1")).toHaveText(name);
}

/** The text that names the focused element: its `aria-labelledby` target's, or its own. */
const focusedName = () =>
  browser.execute(() => {
    const focused = document.activeElement;
    const label = focused?.getAttribute("aria-labelledby");
    return (label ? document.getElementById(label)?.textContent : focused?.textContent) ?? "";
  });

export const waitForFocus = (name: string) =>
  browser.waitUntil(async () => (await focusedName()) === name, {
    timeout: 5_000,
    timeoutMsg: `${name} never took focus`,
  });

/** The sheet's radios in the order drawn: each one's name and whether it is the chosen one. */
export const radios = () =>
  browser.execute(() =>
    [...document.querySelectorAll('[role="dialog"] [role="radio"]')].map((radio) => ({
      label: document.getElementById(radio.getAttribute("aria-labelledby") ?? "")?.textContent ?? "",
      checked: radio.getAttribute("aria-checked") === "true",
    })),
  );

export const checked = async () => (await radios()).filter((radio) => radio.checked).map((radio) => radio.label);

/** Opens the profile's options menu by keyboard alone, and waits until its first item has focus. */
export async function openOptions() {
  await browser.execute(() =>
    document.querySelector<HTMLElement>('main button[aria-label="Profile options"]')?.focus(),
  );
  await browser.keys("Enter");
  await $('[role="menu"]').waitForDisplayed({ timeout: 5_000 });
  await waitForFocus("Rename");
}

/** Opens the options menu, sends the window a blur and checks that the menu stays, then closes it. */
export async function expectMenuOutlivesBlur() {
  await openOptions();
  await sendWindowBlur();
  // Longer than a closed menu takes to leave the page.
  await browser.pause(500);
  await expect($('[role="menu"]')).toBeDisplayed();
  await browser.keys("Escape");
  await $('[role="menu"]').waitForExist({ reverse: true, timeout: 5_000 });
  await expect(optionsButton()).toBeFocused();
}

/** Opens the Window size sheet by keyboard alone, and waits until the chosen radio has focus. */
export async function openSheet() {
  await openOptions();
  await browser.keys("ArrowDown");
  await waitForFocus("Window size");
  await browser.keys("Enter");
  await sheet().waitForDisplayed({ timeout: 5_000 });
  await expect(sheet().$("h2")).toHaveText("Window size");
  await browser.waitUntil(async () => (await checked())[0] === (await focusedName()), {
    timeout: 5_000,
    timeoutMsg: "the chosen size never took focus",
  });
}

/** Moves the sheet's choice to `label` with the arrow keys. */
export async function arrowTo(label: string) {
  const labels = (await radios()).map((radio) => radio.label);
  const from = labels.indexOf((await checked())[0] ?? "");
  const to = labels.indexOf(label);
  if (from < 0 || to < 0) throw new Error(`the sheet offers ${JSON.stringify(labels)}, not ${label}`);
  const step = to > from ? 1 : -1;
  for (let at = from; at !== to; at += step) {
    await browser.keys(step > 0 ? "ArrowDown" : "ArrowUp");
    await waitForFocus(labels[at + step]!);
    await browser.waitUntil(async () => (await checked())[0] === labels[at + step], {
      timeout: 5_000,
      timeoutMsg: `the arrow key focused ${labels[at + step]} and did not choose it`,
    });
  }
}

/** Waits for the sheet to close and checks focus is back on the options button. */
export async function expectClosed() {
  await sheet().waitForDisplayed({ reverse: true, timeout: 10_000 });
  await expect(optionsButton()).toBeFocused();
}

export async function screenshot(name: string) {
  await browser.waitUntil(() => browser.execute(() => document.getAnimations().length === 0), { timeout: 5_000 });
  await browser.saveScreenshot(path.join(import.meta.dirname, "screenshots", `T-133-e2e-${name}.png`));
}
