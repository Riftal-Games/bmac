import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { GAME, madeUpApk, signApk } from "../apk";
import {
  appReadsPick,
  chooseImport,
  importButton,
  importMenu,
  menuItem,
  openImportMenu,
  untilImported,
} from "../importMenu";
import {
  alerts,
  claimVersion,
  expectFocus,
  expectRows,
  idle,
  openSettings,
  reloadToSettings,
  rows,
  screenshot,
  setAsideMadeVersions,
  snapshot,
  versionDir,
  versionsDir,
  type Row,
} from "../versions";

// Every APK here is made up, and the mock signs those that are signed. Google is wdio.conf.ts's mock. It runs signed
// in: it keeps the sign-in of the specs before it, or signs in itself when it runs alone.

const mockUrl = process.env.BMAC_E2E_MOCK_URL ?? "";
// The app's `BMAC_PICK_FILES`: what the next APK import picks.
const pickFiles = process.env.BMAC_E2E_PICK_FILES ?? "";

// The version code the mock offers the account (its newest version's), and one it does not.
const OFFERED = 972_607_101;
const NOT_OFFERED = 972_609_999;
const ARM64 = "config.arm64_v8a";

const BY_POINTER = "99.5.0.01";
const BY_KEYBOARD = "99.6.0.01";

const IMPORT_FOCUS = "BUTTON Import";
const NO_SPLIT = "Pick the files again, adding the Game file (split_config.arm64_v8a.apk).";
const NO_BASE = "Pick the files again, adding the Game file (base.apk).";
const OTHER_APP = "Pick Minecraft's APK files.";
const NOT_GENUINE = "Pick Minecraft's original APK files from Google Play.";
const UNOFFERED = "Use the account that owns the game, or pick another version.";
const INSTALLED = "That version is already installed. Pick another version's files.";

// The pick list's folder is this run's own, and wdio.conf.ts removes it afterwards.
const sources = () => path.join(path.dirname(pickFiles), "apk-sources");
const picks = (files: string[]) => writeFileSync(pickFiles, files.map((file) => `${file}\n`).join(""));

type Build = { code?: number; packageName?: string; signed?: boolean };

/**
 * A made-up base APK and arm64 split of version `name`, written to a folder of their own, each signed by the mock
 * unless `signed` is false.
 */
async function apks(label: string, name: string, { code = OFFERED, packageName = GAME, signed = true }: Build = {}) {
  const folder = path.join(sources(), label);
  mkdirSync(folder, { recursive: true });
  const write = async (file: string, apk: Buffer) => {
    const written = path.join(folder, file);
    writeFileSync(written, signed ? await signApk(apk) : apk);
    return written;
  };
  const base = madeUpApk(
    { package: packageName, versionCode: code, versionName: name },
    { "assets/made-up/a.json": `{"made-up":"${name}"}` },
  );
  const split = madeUpApk(
    { package: packageName, versionCode: code, split: ARM64 },
    { "lib/arm64-v8a/libminecraftpe.so": `made-up library of ${name}` },
  );
  return { base: await write("base.apk", base), split: await write("split_config.arm64_v8a.apk", split) };
}

async function mockState() {
  const response = await fetch(`${mockUrl}/__mock/state`);
  return (await response.json()) as { requests: string[]; foreign: string[] };
}

const requestCount = async () => (await mockState()).requests.length;
const requestsSince = async (from: number) => (await mockState()).requests.slice(from);

async function expectAlerts(wanted: string[]) {
  let last: string[] = [];
  await browser
    .waitUntil(async () => JSON.stringify((last = await alerts())) === JSON.stringify(wanted), { timeout: 10_000 })
    .catch(() => undefined);
  expect(last).toEqual(wanted);
}

const account = () => $('button[aria-label="Account"]');
const signInButton = () => $('[data-testid="account-slot"]').$("button=Sign in");

/** Signs in through the mock's page and accepts its terms, unless an account is already signed in. */
async function signIn() {
  await browser.waitUntil(async () => (await account().isExisting()) || (await signInButton().isExisting()), {
    timeout: 30_000,
    timeoutMsg: "the sidebar never showed an account or Sign in",
  });
  if (await account().isExisting()) return;
  const main = await browser.getWindowHandle();
  await signInButton().click();
  // The sign-in window closes itself; the driver may have followed it, so it goes back to the app's.
  await browser.waitUntil(
    async () => {
      try {
        if ((await browser.getWindowHandles()).length !== 1) return false;
        await browser.switchToWindow(main);
        return await account().isDisplayed();
      } catch {
        return false;
      }
    },
    { timeout: 30_000, timeoutMsg: "the main window never showed the account menu" },
  );
  const terms = $('[role="dialog"]');
  await terms.waitForDisplayed({ timeout: 30_000 });
  await terms.$("button=Accept").click();
  await terms.waitForDisplayed({ reverse: true, timeout: 30_000 });
}

describe("Importing a game version from APK files in Settings", () => {
  let earlier: Row[] = [];
  let pointer: Awaited<ReturnType<typeof apks>>;

  /** The installed rows with `names`, newest first, above the ones the earlier specs left. */
  const listed = (...names: string[]) => [...names.map(idle), ...earlier];

  /** Picks `files` through the menu, and checks that the line is `line` and that nothing was installed. */
  async function refused(files: string[], line: string) {
    const installed = snapshot(versionsDir());
    const source = snapshot(sources());
    picks(files);
    expect(await untilImported(() => chooseImport("APK files"))).toEqual(["true", null]);
    await expectAlerts([line]);
    await expectFocus(IMPORT_FOCUS);
    await expectRows(earlier);
    expect(snapshot(versionsDir())).toEqual(installed);
    expect(snapshot(sources())).toEqual(source);
  }

  before(async () => {
    expect(mockUrl).toMatch(/^http:\/\/localhost:\d+$/);
    expect(appReadsPick("BMAC_PICK_FILES", pickFiles)).toBe(true);
    picks([]);
    pointer = await apks("pointer", BY_POINTER);
    await $('nav[aria-label="Library"] [role="group"] button').waitForDisplayed({ timeout: 30_000 });
    await signIn();
    await reloadToSettings();
    mkdirSync(versionsDir(), { recursive: true });
    await browser.waitUntil(async () => (await rows()) !== null && (await importButton().isExisting()), {
      timeout: 15_000,
    });
    // The list has loaded once it holds a row for each folder in versions.
    const folders = () => readdirSync(versionsDir()).filter((name) => !name.startsWith("."));
    await browser.waitUntil(async () => (await rows())?.length === folders().length, {
      timeout: 15_000,
      timeoutMsg: "Settings never listed the installed versions",
    });
    earlier = (await rows()) ?? [];
  });

  // library.e2e.ts starts on the first profile.
  after(async () => {
    picks([]);
    setAsideMadeVersions();
    await reloadToSettings();
    await $('nav[aria-label="Library"] [role="group"] button').click();
    await expect($("main h1")).toHaveText("Default");
  });

  it("apk import: signed in, the menu has Version folder and APK files, both on", async () => {
    await openImportMenu();
    // Google Play's check after a reload may still be running when the menu opens.
    await browser.waitUntil(async () => (await menuItem("APK files").getAttribute("aria-disabled")) === null, {
      timeout: 20_000,
      timeoutMsg: "APK files never came on",
    });
    await expect(menuItem("Version folder")).not.toHaveAttribute("aria-disabled");
    await expect(menuItem("APK files")).toHaveText("APK files");
    await screenshot("menu-open", "T-151");
    await browser.keys("Escape");
    await importMenu().waitForExist({ reverse: true, timeout: 5_000 });
    await expectFocus(IMPORT_FOCUS);
  });

  it("apk import: a cancelled pick changes nothing", async () => {
    const installed = snapshot(versionsDir());
    const requests = await requestCount();
    picks([]);
    expect(await untilImported(() => chooseImport("APK files"))).toEqual(["true", null]);
    await expectFocus(IMPORT_FOCUS);
    await expectRows(earlier);
    expect(await alerts()).toEqual([]);
    expect(snapshot(versionsDir())).toEqual(installed);
    expect(await requestsSince(requests)).toEqual([]);
  });

  it("apk import: without the arm64 split, or the base APK, the line names the file to add", async () => {
    await refused([pointer.base], NO_SPLIT);
    await screenshot("missing-split", "T-151");
    await refused([pointer.split], NO_BASE);
  });

  it("apk import: another app's APKs are refused without asking Google Play", async () => {
    const other = await apks("other-app", BY_POINTER, { packageName: "org.example.bmacfixture" });
    const requests = await requestCount();
    await refused([other.base, other.split], OTHER_APP);
    expect(await requestsSince(requests)).toEqual([]);
  });

  it("apk import: a version the account is not offered is refused after asking Google Play", async () => {
    const unoffered = await apks("not-offered", BY_POINTER, { code: NOT_OFFERED });
    const requests = await requestCount();
    await refused([unoffered.base, unoffered.split], UNOFFERED);
    expect(await requestsSince(requests)).toContain("GET /fdfe/delivery");
    await screenshot("not-offered", "T-151");
  });

  it("apk import: an unsigned set is refused without asking Google Play", async () => {
    const unsigned = await apks("unsigned", BY_POINTER, { signed: false });
    const requests = await requestCount();
    await refused([unsigned.base, unsigned.split], NOT_GENUINE);
    expect(await requestsSince(requests)).toEqual([]);
    await screenshot("unsigned", "T-151");
  });

  it("apk import: a signed APK with one byte changed is refused without asking Google Play", async () => {
    const changed = await apks("changed", BY_POINTER);
    const bytes = readFileSync(changed.base);
    // Inside the asset's stored bytes, so the zip and the manifest still read as before.
    const at = bytes.indexOf('{"made-up"');
    expect(at).toBeGreaterThan(0);
    bytes[at + 2] ^= 1;
    writeFileSync(changed.base, bytes);
    const requests = await requestCount();
    await refused([changed.base, changed.split], NOT_GENUINE);
    expect(await requestsSince(requests)).toEqual([]);
  });

  it("apk import: after those failures the right files are imported and listed, and the line goes", async () => {
    const source = snapshot(sources());
    const requests = await requestCount();
    claimVersion(BY_POINTER);
    picks([pointer.split, pointer.base]);

    expect(await untilImported(() => chooseImport("APK files"))).toEqual(["true", null]);
    await expectRows(listed(BY_POINTER));
    await expectFocus(IMPORT_FOCUS);
    expect(await alerts()).toEqual([]);
    expect(Object.keys(snapshot(versionDir(BY_POINTER)))).toEqual(
      expect.arrayContaining([
        "./AndroidManifest.xml",
        "./assets/made-up/a.json",
        "./lib/arm64-v8a/libminecraftpe.so",
      ]),
    );
    expect(readdirSync(versionsDir()).filter((name) => name.startsWith("."))).toEqual([]);
    expect(snapshot(sources())).toEqual(source);
    const asked = await requestsSince(requests);
    expect(asked).toContain("GET /fdfe/delivery");
    // The licence check downloads nothing.
    expect(asked.filter((line) => line.startsWith("GET /apk/"))).toEqual([]);
    expect((await mockState()).foreign).toEqual([]);
    await screenshot("after-import", "T-151");
  });

  it("apk import: the same files again say the version is installed", async () => {
    const installed = snapshot(versionsDir());
    picks([pointer.base, pointer.split]);
    await untilImported(() => chooseImport("APK files"));
    await expectAlerts([INSTALLED]);
    await expectFocus(IMPORT_FOCUS);
    await expectRows(listed(BY_POINTER));
    expect(snapshot(versionsDir())).toEqual(installed);
  });

  it("apk import: by keyboard, open, move, close and choose, with focus back on Import", async () => {
    await openSettings();
    const keyboard = await apks("keyboard", BY_KEYBOARD);
    const focusImport = async () => {
      await browser.execute(() => document.querySelector<HTMLElement>("main [data-import-menu]")?.focus());
      await expectFocus(IMPORT_FOCUS);
    };
    const openByKey = async () => {
      await browser.keys("Enter");
      await importMenu().waitForDisplayed({ timeout: 5_000 });
      await expectFocus("DIV Version folder");
    };

    await focusImport();
    await openByKey();
    await browser.keys("ArrowDown");
    await expectFocus("DIV APK files");
    await screenshot("menu-keyboard", "T-151");
    await browser.keys("Escape");
    await importMenu().waitForExist({ reverse: true, timeout: 5_000 });
    await expectFocus(IMPORT_FOCUS);

    // "Version folder", with a pick that is cancelled.
    await openByKey();
    expect(await untilImported(() => browser.keys("Enter"))).toEqual(["true", null]);
    await expect(importMenu()).not.toBeExisting();
    await expectFocus(IMPORT_FOCUS);
    await expectRows(listed(BY_POINTER));

    claimVersion(BY_KEYBOARD);
    picks([keyboard.base, keyboard.split]);
    await openByKey();
    await browser.keys("ArrowDown");
    await expectFocus("DIV APK files");
    expect(await untilImported(() => browser.keys("Enter"))).toEqual(["true", null]);
    await expectRows(listed(BY_KEYBOARD, BY_POINTER));
    await expectFocus(IMPORT_FOCUS);
    expect(await alerts()).toEqual([]);
  });
});
