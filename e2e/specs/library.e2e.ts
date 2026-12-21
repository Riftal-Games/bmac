import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { keychainState, UNREADABLE } from "../keychain";

// Set by wdio.conf.ts, which starts the mock (crates/launcher-core/examples/mock_google.rs) and the data folder.
const mockUrl = process.env.BMAC_E2E_MOCK_URL ?? "";
const dataDir = process.env.BMAC_E2E_DATA_DIR ?? "";

const RENAMED = "Second run";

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
    await browser.execute((element) => (element as unknown as HTMLElement).focus(), item);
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
