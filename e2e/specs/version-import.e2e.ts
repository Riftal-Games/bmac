import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { dataDir, profilesText, selectProfile, storedProfile, type StoredProfile } from "../windowSize";
import {
  alerts,
  askToDelete,
  buttonFocus,
  claimVersion,
  deleteButton,
  dialog,
  expectDialogGone,
  expectFocus,
  expectNoList,
  expectRows,
  idle,
  openSettings,
  reloadToSettings,
  screenshot,
  setAsideMadeVersions,
  snapshot,
  versionDir,
  versionsDir,
  type Row,
} from "../versions";

// Needs no installed version, and no sign-in: it runs after versions-last.e2e.ts and before google-download.e2e.ts.

// The app's `BMAC_PICK_FOLDER`: what the next version import picks.
const pickFolder = process.env.BMAC_E2E_PICK_FOLDER ?? "";

const FIRST = "99.2.0.01";
const SECOND = "99.3.0.01";
const HAD_IT = "Had it already";
const IMPORT_FOCUS = "BUTTON Import";
const NOT_A_VERSION = "Choose a Minecraft version folder.";
const INSTALLED = "That version is already installed. Choose another folder.";
const WAIT = "Wait for the import to finish";

// The pick list's folder is this run's own, and wdio.conf.ts removes it afterwards.
const sources = () => path.join(path.dirname(pickFolder), "version-sources");
const picks = (folder: string | null) => writeFileSync(pickFolder, folder === null ? "" : `${folder}\n`);

const profilesFile = () => path.join(dataDir, "profiles.json");
const entries = (folder: string) => (existsSync(folder) ? readdirSync(folder).sort() : []);

/**
 * Whether this run's app has the folder pick in its environment. Without it Import opens the real folder panel, so
 * nothing presses Import before this holds. The environment is never printed.
 */
function appReadsPickFolder(): boolean {
  const binary = path.resolve(import.meta.dirname, "../../target/debug/bmac-app");
  const found = spawnSync("pgrep", ["-f", binary], { encoding: "utf8" });
  const environments = found.stdout
    .split("\n")
    .filter(Boolean)
    .map((pid) => spawnSync("ps", ["eww", "-o", "command=", "-p", pid], { encoding: "utf8" }).stdout)
    .filter((environment) => environment.includes(`BMAC_DATA_DIR=${dataDir}`));
  return environments.length === 1 && environments[0]!.includes(`BMAC_PICK_FOLDER=${pickFolder}`);
}

/**
 * A binary AndroidManifest.xml with a `manifest` element alone, holding `package`, `android:versionCode` and
 * `android:versionName`, in the chunk layout of launcher-core's test fixtures (apk/fixture.rs).
 */
function binaryManifest(packageName: string, versionName: string): Buffer {
  const u16 = (...values: number[]) => {
    const bytes = Buffer.alloc(values.length * 2);
    values.forEach((value, index) => bytes.writeUInt16LE(value, index * 2));
    return bytes;
  };
  const u32 = (...values: number[]) => {
    const bytes = Buffer.alloc(values.length * 4);
    values.forEach((value, index) => bytes.writeUInt32LE(value >>> 0, index * 4));
    return bytes;
  };
  const chunk = (type: number, header: Buffer, body: Buffer) =>
    Buffer.concat([u16(type, 8 + header.length), u32(8 + header.length + body.length), header, body]);
  const node = (type: number, body: Buffer) => chunk(type, u32(1, 0xffffffff), body);

  // The names that have resource ids come first, to line up with the resource map.
  const strings = [
    "versionCode",
    "versionName",
    "android",
    "http://schemas.android.com/apk/res/android",
    "manifest",
    "package",
    packageName,
    versionName,
  ];
  const at = (text: string) => strings.indexOf(text);
  const encoded = strings.map((text) => Buffer.concat([u16(text.length), Buffer.from(text, "utf16le"), u16(0)]));
  const offsets = encoded.map((_, index) => encoded.slice(0, index).reduce((sum, bytes) => sum + bytes.length, 0));
  const data = Buffer.concat(encoded);
  const padded = Buffer.concat([data, Buffer.alloc((4 - (data.length % 4)) % 4)]);
  const pool = chunk(
    0x0001,
    u32(strings.length, 0, 0, 28 + strings.length * 4, 0),
    Buffer.concat([u32(...offsets), padded]),
  );

  const none = 0xffffffff;
  const android = at("http://schemas.android.com/apk/res/android");
  // ns, name, rawValue, then a Res_value: size, a zero byte and the type, data.
  const attribute = (ns: number, name: string, raw: number, type: number, value: number) =>
    Buffer.concat([u32(ns, at(name), raw), u16(8, type << 8), u32(value)]);
  const attributes = [
    attribute(android, "versionCode", none, 0x10, 1),
    attribute(android, "versionName", at(versionName), 0x03, at(versionName)),
    attribute(none, "package", at(packageName), 0x03, at(packageName)),
  ];
  const namespace = u32(at("android"), android);
  return chunk(
    0x0003,
    Buffer.alloc(0),
    Buffer.concat([
      pool,
      chunk(0x0180, Buffer.alloc(0), u32(0x0101021b, 0x0101021c)),
      node(0x0100, namespace),
      node(
        0x0102,
        Buffer.concat([u32(none, at("manifest")), u16(20, 20, attributes.length, 0, 0, 0), ...attributes]),
      ),
      node(0x0103, u32(none, at("manifest"))),
      node(0x0101, namespace),
    ]),
  );
}

/** A made-up extracted version named `name`, with one file that an import does not take. */
function sourceVersion(name: string): string {
  const folder = path.join(sources(), `made-up ${name}`);
  mkdirSync(path.join(folder, "lib/arm64-v8a"), { recursive: true });
  mkdirSync(path.join(folder, "assets/made-up"), { recursive: true });
  writeFileSync(path.join(folder, "AndroidManifest.xml"), binaryManifest("com.mojang.minecraftpe", name));
  writeFileSync(path.join(folder, "lib/arm64-v8a/libminecraftpe.so"), `made-up library of ${name}`);
  writeFileSync(path.join(folder, "assets/made-up/a.json"), `{"made-up":"${name}"}`);
  writeFileSync(path.join(folder, "notes.txt"), "not part of a version");
  return folder;
}

/** What an import of `folder` leaves in `versions`: all of it but the notes. */
function imported(folder: string) {
  const taken = snapshot(folder);
  delete taken["./notes.txt"];
  return taken;
}

const importButton = () => $("//main//section[.//h2[text()='Game versions']]//button[1]");

type Seen = { busy: string | null; focused: string | null };
type Watched = Window & { importSeen?: Seen[]; importWatcher?: MutationObserver };

/** Records each change of the Import button's busy state, with what had focus then. */
const watchImport = () =>
  browser.execute(() => {
    const heading = [...document.querySelectorAll("main h2")].find((h2) => h2.textContent === "Game versions")!;
    const button = heading.closest("section")!.querySelector("button")!;
    const page = window as Watched;
    page.importSeen = [];
    // One watcher at a time, so an earlier press's does not record this one too.
    page.importWatcher?.disconnect();
    page.importWatcher = new MutationObserver(() => {
      page.importSeen!.push({
        busy: button.getAttribute("aria-busy"),
        focused: document.activeElement?.textContent ?? null,
      });
    });
    page.importWatcher.observe(button, { attributeFilter: ["aria-busy"] });
  });

/** Presses Import and waits until it has been busy and is not anymore. Returns what it showed on the way. */
async function pressImport(): Promise<Seen[]> {
  await watchImport();
  await importButton().click();
  let seen: Seen[] = [];
  await browser.waitUntil(
    async () => {
      seen = await browser.execute(() => (window as Watched).importSeen ?? []);
      return seen.length >= 2 && seen.at(-1)!.busy === null;
    },
    { timeout: 20_000, timeoutMsg: "Import was never busy and then done" },
  );
  return seen;
}

async function expectAlerts(wanted: string[]) {
  let last: string[] = [];
  await browser
    .waitUntil(async () => JSON.stringify((last = await alerts())) === JSON.stringify(wanted), { timeout: 10_000 })
    .catch(() => undefined);
  expect(last).toEqual(wanted);
}

const sidebarLines = () =>
  browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll('nav[aria-label="Library"] [role="group"] button')].map((button) => [
        document.getElementById(button.getAttribute("aria-labelledby") ?? "")?.textContent ?? "",
        document.getElementById(button.getAttribute("aria-describedby") ?? "")?.textContent ?? "",
      ]),
    ),
  );

/** The version picker's groups as drawn, each with its options. */
const pickerGroups = () =>
  browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll('[role="listbox"] [role="group"]')].map((group) => [
        document.getElementById(group.getAttribute("aria-labelledby") ?? "")?.textContent ?? "",
        [...group.querySelectorAll('[role="option"]')].map((option) => option.textContent ?? ""),
      ]),
    ),
  );

/** Holds the lock on `versions`, as another bmac's delete would, until the returned function lets go. */
async function holdVersions() {
  const holder: ChildProcess = spawn(
    "/usr/bin/perl",
    [
      "-e",
      'use Fcntl qw(:flock); open(my $f, "<", $ARGV[0]) or die; flock($f, LOCK_EX) or die; $| = 1; print "held\\n"; <STDIN>;',
      versionsDir(),
    ],
    { stdio: ["pipe", "pipe", "inherit"] },
  );
  await new Promise<void>((resolve, reject) => {
    holder.stdout!.once("data", () => resolve());
    holder.once("exit", (code) => reject(new Error(`perl exited with ${code}`)));
  });
  const exited = new Promise((resolve) => holder.once("exit", resolve));
  return async () => {
    holder.stdin!.end();
    await exited;
  };
}

describe("Importing a game version folder from Settings", () => {
  let profilesBefore = "";
  let first = "";
  let plain = "";
  let release: (() => Promise<void>) | null = null;

  before(async () => {
    expect(dataDir).not.toBe("");
    expect(pickFolder).not.toBe("");
    picks(null);
    expect(appReadsPickFolder()).toBe(true);
    expect(entries(versionsDir())).toEqual([]);

    first = sourceVersion(FIRST);
    plain = path.join(sources(), "just a folder");
    mkdirSync(plain, { recursive: true });
    writeFileSync(path.join(plain, "notes.txt"), "not a version");

    // A profile that has the version before it is on this Mac.
    profilesBefore = profilesText();
    const store = JSON.parse(profilesBefore) as { next_id: number; profiles: StoredProfile[] };
    store.profiles.push({ id: `p${store.next_id++}`, name: HAD_IT, version: FIRST, window: null });
    writeFileSync(profilesFile(), JSON.stringify(store));
    await reloadToSettings();
  });

  // google-download.e2e.ts starts from an empty installed list and the first profile.
  after(async () => {
    await release?.();
    picks(null);
    if (profilesBefore) writeFileSync(profilesFile(), profilesBefore);
    setAsideMadeVersions();
    await reloadToSettings();
    await $('nav[aria-label="Library"] [role="group"] button').click();
    await expect($("main h1")).toHaveText("Default");
  });

  it("version import: with none installed there is Import and no list", async () => {
    await expectNoList();
    expect(await alerts()).toEqual([]);
    expect(entries(versionsDir())).toEqual([]);
    await screenshot("button", "T-148");
  });

  it("version import: Cancel changes nothing, keeps focus on Import, and Import can be pressed again", async () => {
    const source = snapshot(sources());
    const profiles = profilesText();
    picks(null);

    // The second press shows that the first left nothing running.
    for (let press = 0; press < 2; press++) {
      const seen = await pressImport();
      expect(seen.map((change) => change.busy)).toEqual(["true", null]);
      await expectFocus(IMPORT_FOCUS);
      await expectNoList();
      expect(await alerts()).toEqual([]);
    }
    expect(entries(versionsDir())).toEqual([]);
    expect(snapshot(sources())).toEqual(source);
    expect(profilesText()).toBe(profiles);
  });

  it("version import: a version folder is copied in, listed, and left as it was", async () => {
    expect((await sidebarLines())[HAD_IT]).toBe(`${FIRST} · Not downloaded`);
    // A reload would drop this.
    await browser.execute(() => {
      (window as Window & { notReloaded?: boolean }).notReloaded = true;
    });
    const source = snapshot(sources());
    claimVersion(FIRST);
    picks(first);

    const seen = await pressImport();
    expect(seen[0]).toEqual({ busy: "true", focused: expect.stringContaining("Import") });
    await expectRows([idle(FIRST)]);
    await expectFocus(IMPORT_FOCUS);
    expect(await alerts()).toEqual([]);
    // Nothing else is in versions, so no temporary folder of the copy is left.
    expect(entries(versionsDir())).toEqual([FIRST]);
    expect(snapshot(versionDir(FIRST))).toEqual(imported(first));
    expect(snapshot(sources())).toEqual(source);
    await screenshot("after-import", "T-148");
  });

  it("version import: without a reload a profile can use it", async () => {
    await browser.waitUntil(async () => (await sidebarLines())[HAD_IT] === FIRST, {
      timeout: 10_000,
      timeoutMsg: "the profile that had the version still says it is not downloaded",
    });
    await selectProfile(HAD_IT);
    await expect($("main")).not.toHaveText(expect.stringContaining("Not downloaded"));

    await selectProfile("Default");
    expect(storedProfile("Default").version).toBe(null);
    await $('[data-testid="profile-version"] button').click();
    await $('[role="listbox"]').waitForDisplayed({ timeout: 10_000 });
    expect((await pickerGroups())["Installed"]).toEqual([FIRST]);
    await screenshot("picker", "T-148");
    await $('[role="listbox"]').$(`[role="option"]*=${FIRST}`).click();
    await $('[role="listbox"]').waitForExist({ reverse: true, timeout: 10_000 });
    await browser.waitUntil(() => storedProfile("Default").version === FIRST, {
      timeout: 10_000,
      timeoutMsg: "profiles.json never held the imported version for Default",
    });
    await expect($('[data-testid="profile-version"]')).toHaveText(FIRST);
    expect(await browser.execute(() => (window as Window & { notReloaded?: boolean }).notReloaded)).toBe(true);
    await openSettings();
    await expectRows([idle(FIRST)]);
  });

  it("version import: a plain folder and a repeat each say why, and asking to delete clears the line", async () => {
    const source = snapshot(sources());
    const installed = snapshot(versionsDir());

    picks(plain);
    await pressImport();
    await expectAlerts([NOT_A_VERSION]);
    await expectFocus(IMPORT_FOCUS);
    await expectRows([idle(FIRST)]);
    expect(snapshot(versionsDir())).toEqual(installed);
    await screenshot("not-a-version", "T-148");

    picks(first);
    await pressImport();
    await expectAlerts([INSTALLED]);
    await expectFocus(IMPORT_FOCUS);
    await expectRows([idle(FIRST)]);
    expect(snapshot(versionsDir())).toEqual(installed);

    await askToDelete(FIRST);
    await expectAlerts([]);
    await dialog().$("button=Cancel").click();
    await expectDialogGone();
    await expectFocus(buttonFocus(FIRST));
    expect(await alerts()).toEqual([]);
    expect(snapshot(versionsDir())).toEqual(installed);
    expect(snapshot(sources())).toEqual(source);
  });

  it("version import: while one runs Import is busy and Delete is off, and both come back", async () => {
    const second = sourceVersion(SECOND);
    const source = snapshot(sources());
    const kept = snapshot(versionDir(FIRST));
    claimVersion(SECOND);
    // What an import that did not finish would leave. The app moves it away under the versions lock, so holding the
    // lock keeps the import running after its copy.
    mkdirSync(versionDir(SECOND));
    writeFileSync(path.join(versionDir(SECOND), "made-up"), "e2e");
    await reloadToSettings();
    await expectRows([idle(FIRST)]);

    release = await holdVersions();
    picks(second);
    await watchImport();
    await importButton().click();
    const off: Row = { ...idle(FIRST), off: true, reason: WAIT };
    await expectRows([off]);
    await expect(importButton()).toHaveText("Importing");
    await expect(importButton()).toHaveAttribute("aria-busy", "true");
    await expect(importButton()).toHaveAttribute("aria-disabled", "true");
    await browser.waitUntil(() => entries(versionsDir()).some((name) => name.startsWith(".extract-")), {
      timeout: 10_000,
      timeoutMsg: "the import made no temporary folder",
    });
    await screenshot("importing", "T-148");

    // Neither press does anything: a second import would pick the plain folder and leave a line.
    picks(plain);
    await importButton().click();
    await deleteButton(FIRST).click();
    // A dialog would be up by the time the page has drawn twice.
    await browser.execute(
      () => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
    );
    await expect(dialog()).not.toBeExisting();
    expect(await alerts()).toEqual([]);
    await expect(importButton()).toHaveText("Importing");
    expect(entries(versionDir(SECOND))).toEqual(["made-up"]);
    // The panel leaves focus on nothing, and it must end up on Import.
    await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());

    await release();
    release = null;
    await expectRows([idle(SECOND), idle(FIRST)]);
    await expect(importButton()).toHaveText("Import");
    await expect(importButton()).not.toHaveAttribute("aria-busy");
    await expect(importButton()).not.toHaveAttribute("aria-disabled");
    await expectFocus(IMPORT_FOCUS);
    expect(await browser.execute(() => (window as Watched).importSeen?.map((change) => change.busy))).toEqual([
      "true",
      null,
    ]);
    expect(await alerts()).toEqual([]);
    expect(entries(versionsDir())).toEqual([FIRST, SECOND]);
    expect(snapshot(versionDir(SECOND))).toEqual(imported(second));
    expect(snapshot(versionDir(FIRST))).toEqual(kept);
    expect(snapshot(sources())).toEqual(source);
  });
});
