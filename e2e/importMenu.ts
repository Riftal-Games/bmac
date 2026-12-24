import { spawnSync } from "node:child_process";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { dataDir } from "./windowSize";

/**
 * Whether this run's app has `variable` set to `file` in its environment. Without its pick variable a choice in the
 * Import menu opens the real panel, so nothing chooses one before this holds. The environment is never printed.
 */
export function appReadsPick(variable: "BMAC_PICK_FILES" | "BMAC_PICK_FOLDER", file: string): boolean {
  const binary = path.resolve(import.meta.dirname, "../target/debug/bmac-app");
  const found = spawnSync("pgrep", ["-f", binary], { encoding: "utf8" });
  const environments = found.stdout
    .split("\n")
    .filter(Boolean)
    .map((pid) => spawnSync("ps", ["eww", "-o", "command=", "-p", pid], { encoding: "utf8" }).stdout)
    .filter((environment) => environment.includes(`BMAC_DATA_DIR=${dataDir}`));
  return file !== "" && environments.length === 1 && environments[0]!.includes(`${variable}=${file}`);
}

export const importButton = () => $("//main//section[.//h2[text()='Game versions']]//button[1]");
export const importMenu = () => $('[role="menu"]');
export const menuItem = (label: string) => importMenu().$(`[role="menuitem"]*=${label}`);

/** Waits for the open menu to have faded in. */
const menuShown = () =>
  browser.waitUntil(
    () =>
      browser.execute(() => {
        let node: Element | null = document.querySelector('[role="menu"]');
        if (!node) return false;
        for (; node; node = node.parentElement) if (getComputedStyle(node).opacity !== "1") return false;
        return true;
      }),
    { timeout: 5_000, timeoutMsg: "the Import menu never finished fading in" },
  );

// Radix opens a menu on pointerdown. Where a WebDriver click doesn't, Enter on the focused trigger does.
export async function openImportMenu() {
  await importButton().click();
  if (!(await importMenu().isDisplayed())) {
    await browser.execute(() => document.querySelector<HTMLElement>("main [data-import-menu]")?.focus());
    await browser.keys("Enter");
  }
  await importMenu().waitForDisplayed({ timeout: 5_000 });
  await menuShown();
}

/** Opens the Import menu and chooses `label`, by a click, or by Enter on the item where the click doesn't land. */
export async function chooseImport(label: "Version folder" | "APK files") {
  await openImportMenu();
  const item = menuItem(label);
  await expect(item).not.toHaveAttribute("aria-disabled");
  await item.click();
  if (await importMenu().isDisplayed()) {
    await browser.execute((element) => (element as unknown as HTMLElement).focus(), await item);
    await browser.keys("Enter");
  }
  await importMenu().waitForExist({ reverse: true, timeout: 5_000 });
}

type Seen = { busy: string | null };
type Watched = Window & { importSeen?: Seen[]; importWatcher?: MutationObserver };

/** Records each change of the Import button's busy state. */
export const watchImport = () =>
  browser.execute(() => {
    const button = document.querySelector("main [data-import-menu]")!;
    const page = window as Watched;
    page.importSeen = [];
    // One watcher at a time, so an earlier press's does not record this one too.
    page.importWatcher?.disconnect();
    page.importWatcher = new MutationObserver(() => {
      page.importSeen!.push({ busy: button.getAttribute("aria-busy") });
    });
    page.importWatcher.observe(button, { attributeFilter: ["aria-busy"] });
  });

export const busySeen = () =>
  browser.execute(() => ((window as Watched).importSeen ?? []).map((change) => change.busy));

/** Runs `choose` and waits until Import has been busy and is not anymore. Returns the busy states on the way. */
export async function untilImported(choose: () => Promise<unknown>): Promise<(string | null)[]> {
  await watchImport();
  await choose();
  let seen: (string | null)[] = [];
  await browser.waitUntil(
    async () => {
      seen = await busySeen();
      return seen.length >= 2 && seen.at(-1) === null;
    },
    { timeout: 20_000, timeoutMsg: "Import was never busy and then done" },
  );
  return seen;
}
