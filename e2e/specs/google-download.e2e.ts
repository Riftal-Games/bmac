import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, rmSync } from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { expectHeaderFits } from "../header";
import { keychainStamp, keychainState, UNREADABLE } from "../keychain";

// Set by wdio.conf.ts, which starts the mock (crates/launcher-core/examples/mock_google.rs) and the data folder.
const mockUrl = process.env.BMAC_E2E_MOCK_URL ?? "";
const dataDir = process.env.BMAC_E2E_DATA_DIR ?? "";
// The `BMAC_LAUNCH_HASHES` file the app checks the launch files against: `<sha256>  <path under the data folder>`.
const launchHashes = process.env.BMAC_E2E_LAUNCH_HASHES ?? "";

// The card's labels for the mock's files (ui/src/versions/downloadText.ts): one for base.apk and the native split, and
// one for every launch file.
const GAME = "Game";
const OTHER_FILES = "Other files";
// The mock's path of a file each label stays up for while the mock holds it.
const GAME_FILE = "/apk/base.apk";
const PLAYFAB_ARCHIVE = "/launch-files/playfab.zip";
const PLAYFAB = "launch-files/mods/patches/libPlayFabMultiplayer.so";
const SUBSTITUTE_SPLIT = "GET /apk/1.26.0.2-split.apk";

type MockState = {
  requests: string[];
  foreign: string[];
  accept_tos: number;
  newest: string;
  older: string;
  email: string;
};

async function mockState(): Promise<MockState> {
  const response = await fetch(`${mockUrl}/__mock/state`);
  return (await response.json()) as MockState;
}

/** Each launch file a download places, with the sha256 the mock served it with. */
function expectedLaunchFiles(): { file: string; sha256: string }[] {
  return readFileSync(launchHashes, "utf8")
    .split("\n")
    .filter(Boolean)
    .map((line) => {
      const [sha256, file] = line.split(/\s+/);
      return { file, sha256 };
    });
}

const sha256 = (file: string) => createHash("sha256").update(readFileSync(file)).digest("hex");

/** Processes started for this run's data folder, whose path every launch passes in its arguments. */
const thisRunsProcesses = () =>
  spawnSync("pgrep", ["-f", "--", dataDir], { encoding: "utf8" }).stdout.split("\n").filter(Boolean);

type DownloadRecord = { bars: number; card: boolean; actionBesideCard: boolean; labels: string[] };

/**
 * Records every change of the pane during the next download in `window.downloadRecord`, as a WebDriver poll sees only
 * some of them: how many bars the pane ever held, whether the card stood in for the main action, and every file name
 * it showed.
 */
async function recordDownload() {
  await browser.execute(() => {
    const record = { bars: 0, card: false, actionBesideCard: false, labels: [] as string[] };
    (window as unknown as { downloadRecord: typeof record }).downloadRecord = record;
    const look = () => {
      const main = document.querySelector("main");
      if (!main) return;
      record.bars = Math.max(record.bars, main.querySelectorAll('[role="progressbar"]').length);
      const card = main.querySelector('[data-testid="download-card"]');
      if (!card) return;
      record.card = true;
      if (main.querySelector("button[data-main-action]")) record.actionBesideCard = true;
      const label = card.querySelector("[data-current-file]")?.textContent;
      if (label && !record.labels.includes(label)) record.labels.push(label);
    };
    new MutationObserver(look).observe(document.body, { subtree: true, childList: true, characterData: true });
  });
}

const downloadRecord = () =>
  browser.execute(() => (window as unknown as { downloadRecord: DownloadRecord }).downloadRecord);

/**
 * Makes the mock leave requests for `file` unanswered until `release`. The mock's files arrive in milliseconds, and the
 * page draws only the newest of the progress events that reach it together, so a page that falls behind never shows a
 * label whose files are all done. The app gives up on a held request after 30 s.
 */
async function hold(file: string) {
  await mockPost(`hold${file}`);
}

async function release(file: string) {
  await mockPost(`release${file}`);
}

async function mockPost(command: string) {
  const response = await fetch(`${mockUrl}/__mock/${command}`, { method: "POST" });
  if (!response.ok) throw new Error(`the mock answered ${command} with ${response.status}`);
}

/** Releases `file`, which keeps `label` up, once the download card has shown `label`. Fails if it never does. */
async function releaseOnceShown(label: string, file: string) {
  try {
    await browser.waitUntil(async () => (await downloadRecord()).labels.includes(label), { timeout: 20_000 });
  } catch {
    const { labels } = await downloadRecord();
    throw new Error(`the download card never showed "${label}"; it showed ${JSON.stringify(labels)}`);
  } finally {
    await release(file);
  }
}

const account = () => $('button[aria-label="Account"]');
const versionTrigger = () => $('main [role="combobox"]');
const mainAction = () => $("main button[data-main-action]");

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

/** Waits until the header's main action reads `label`, enabled. The download card hides it while a download runs. */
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

// Radix opens the list on pointerdown and picks an option on pointerup. Where a WebDriver click doesn't, the keyboard
// does.
async function openPicker() {
  const list = $('[role="listbox"]');
  await versionTrigger().click();
  if (!(await list.isDisplayed())) {
    await browser.execute(() => document.querySelector<HTMLElement>('main [role="combobox"]')?.focus());
    await browser.keys("Enter");
  }
  await list.waitForDisplayed({ timeout: 5_000 });
  return list;
}

// Waits until the pane under `selector` has faded in and the sidebar's selection has stopped sliding, so a screenshot
// shows the settled screen.
async function settled(selector: string) {
  await browser.waitUntil(() =>
    browser.execute((target) => {
      let node: Element | null = document.querySelector(target);
      if (!node) return false;
      for (; node; node = node.parentElement) if (getComputedStyle(node).opacity !== "1") return false;
      const current = document.querySelector('nav [aria-current="page"]');
      const highlight = current?.querySelector(":scope > span[aria-hidden]");
      if (!current || !highlight) return true;
      const [a, b] = [current.getBoundingClientRect(), highlight.getBoundingClientRect()];
      return Math.abs(a.top - b.top) < 1 && Math.abs(a.height - b.height) < 1;
    }, selector),
  );
}

// Radix opens the menu on pointerdown. If a WebDriver click doesn't open it, Enter on the focused trigger must.
async function openAccountMenu() {
  const menu = $('[role="menu"]');
  await account().click();
  if (!(await menu.isDisplayed())) {
    await browser.execute(() => document.querySelector<HTMLElement>('button[aria-label="Account"]')?.focus());
    await browser.keys("Enter");
    await menu.waitForDisplayed({ timeout: 5_000 });
  }
  // The menu fades in; waiting for it to settle keeps the screenshot from catching it half drawn.
  await browser.waitUntil(() =>
    browser.execute(() => getComputedStyle(document.querySelector('[role="menu"]')!).opacity === "1"),
  );
  return menu;
}

describe("Google sign-in, terms and download against the local mock", () => {
  before(() => {
    expect(mockUrl).toMatch(/^http:\/\/localhost:\d+$/);
    expect(dataDir).not.toBe("");
  });

  // The later specs share the mock, so nothing stays held when a test that releases a file didn't run.
  after(async () => {
    await release(GAME_FILE);
    await release(PLAYFAB_ARCHIVE);
  });

  // An empty data folder gets one profile, "Default", with no version, on the first profile list.
  it("shows the Default profile with no version", async () => {
    const first = $('nav[aria-label="Library"] [role="group"] button');
    await first.waitForClickable({ timeout: 20_000 });
    await first.click();
    await expect(first).toHaveAttribute("aria-current", "page");
    await expect($("main h1")).toHaveText("Default");
    await expect($('[data-testid="profile-version"]')).toHaveText("Choose a version");
    await settled('[data-testid="profile-version"]');
    await expect(mainAction()).toHaveText("Sign in to play", { wait: 20_000 });
    await expectHeaderFits("signed out, no version", ["name", "options", "picker", "action", "line", "tabs"]);
  });

  // The mock also lists an older version without a launch recipe, which bmac hides.
  it("opens the version picker with only the versions bmac can launch", async () => {
    const { newest, older } = await mockState();
    const list = await openPicker();
    // The remote list may still be loading when the picker opens.
    await expect(list).toHaveText(expect.stringContaining(newest), { wait: 20_000 });
    await expect(list).toHaveText(expect.stringContaining("Available"));
    await expect(list).not.toHaveText(expect.stringContaining(older));
    // The list fades in; waiting for it to settle keeps the screenshot from catching it half drawn.
    await browser.waitUntil(() =>
      browser.execute(() => {
        const box = document.querySelector('[role="listbox"] > *');
        return box !== null && getComputedStyle(box).opacity === "1";
      }),
    );
  });

  it("closes the version picker with Escape, back on the trigger", async () => {
    await browser.keys("Escape");
    await $('[role="listbox"]').waitForDisplayed({ reverse: true });
    await expect(versionTrigger()).toBeFocused();
    await expect(versionTrigger()).toHaveText("Choose a version");
    // The chevron turns back as the list closes; the screenshot waits for it.
    await browser.waitUntil(() => browser.execute(() => document.getAnimations().length === 0));
  });

  it("starts signed out, with Sign in in the sidebar's corner and Sign in to play in the header", async () => {
    const signIn = $('[data-testid="account-slot"]').$("button=Sign in");
    await signIn.waitForClickable({ timeout: 20_000 });
    await expect($('button[aria-label="Account"]')).not.toBeExisting();
    await expect(mainAction()).toHaveText("Sign in to play");
  });

  it("signs in through the fake sign-in page", async () => {
    const signIn = $("button=Sign in");
    await signIn.waitForClickable({ timeout: 20_000 });
    const main = await browser.getWindowHandle();
    await signIn.click();
    // The WebDriver may follow the sign-in window while it is open, and that window closes itself. Once only one
    // window is left it is the app's, so the driver goes back to it and looks for the account menu there.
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
  });

  it("opens the account menu with the e-mail and Sign out", async () => {
    const { email } = await mockState();
    // The terms dialog opens by itself after sign-in; Not now closes it without answering Google.
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed({ timeout: 30_000 });
    await dialog.$("button=Not now").click();
    await dialog.waitForDisplayed({ reverse: true });
    expect((await mockState()).accept_tos).toBe(0);

    const menu = await openAccountMenu();
    await expect(menu).toHaveText(expect.stringContaining(email));
    await expect(menu.$('[role="menuitem"]')).toHaveText("Sign out");
  });

  it("closes the account menu with Escape, back on the avatar", async () => {
    await browser.keys("Escape");
    await $('[role="menu"]').waitForDisplayed({ reverse: true });
    await expect(account()).toBeFocused();
    expect((await mockState()).accept_tos).toBe(0);
    await expectHeaderFits("signed in, no version", ["name", "options", "picker", "action", "line", "tabs"]);
  });

  it("chooses the newest version for the Default profile in the picker", async () => {
    const { newest } = await mockState();
    const list = await openPicker();
    const option = list.$(`[role="option"]*=${newest}`);
    await option.waitForDisplayed({ timeout: 20_000 });
    await option.click();
    if (await list.isDisplayed()) {
      await browser.execute((element) => (element as unknown as HTMLElement).focus(), option);
      await browser.keys("Enter");
    }
    await list.waitForDisplayed({ reverse: true, timeout: 5_000 });
    await expect(versionTrigger()).toHaveAttribute("aria-label", `Version ${newest}`, { wait: 10_000 });
    await expect($('nav[aria-label="Library"]')).toHaveText(expect.stringContaining(`${newest} · Not downloaded`));
    // Only the sidebar marks a version not downloaded; the header's Download is enough there.
    await expect($("main")).not.toHaveText(expect.stringContaining("Not downloaded"));
    await browser.waitUntil(() => browser.execute(() => document.getAnimations().length === 0));
  });

  it("shows Google Play's terms and sends acceptTos only on Accept", async () => {
    await expect(mainAction()).toHaveText("Download");
    await expect(mainAction()).toHaveAttribute("aria-disabled", "true");
    await $("main").$("button=Review terms").waitForDisplayed();
    await expectHeaderFits("a version chosen, terms to review", [
      "name",
      "options",
      "picker",
      "action",
      "line",
      "tabs",
    ]);
    await $("main").$("button=Review terms").click();
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed({ timeout: 30_000 });
    await expect(dialog.$('[aria-label="Terms from Google"]')).toHaveText(
      expect.stringContaining("Fake Google Play terms"),
    );
    const accept = dialog.$("button=Accept");
    await expect(accept).toHaveAttribute("aria-disabled", "false");
    expect((await mockState()).accept_tos).toBe(0);

    await accept.click();
    await waitForAction("Download");
    expect((await mockState()).accept_tos).toBe(1);
  });

  // The mock's toc keeps sending the accepted terms, as Google's does; only other terms bring the screen back. The
  // header's Download starts a download that the changed terms stop.
  it("shows the terms again, sending nothing, when Google changes them", async () => {
    await fetch(`${mockUrl}/__mock/change-terms`, { method: "POST" });
    await waitForAction("Download");
    await mainAction().click();

    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed({ timeout: 30_000 });
    await expect(dialog.$('[aria-label="Terms from Google"]')).toHaveText(
      expect.stringContaining("Changed fake Google Play terms"),
    );
    expect((await mockState()).accept_tos).toBe(1);

    await dialog.$("button=Accept").click();
    await dialog.waitForDisplayed({ reverse: true, timeout: 30_000 });
    // The stopped download leaves the header's Download, which turns on again once Play is ready.
    await waitForAction("Download");
    expect((await mockState()).accept_tos).toBe(2);
  });

  it("starts the download from the header, with one bar in the main action's place", async () => {
    const { newest } = await mockState();
    await waitForAction("Download");
    await recordDownload();
    // Held into the next test, so the screenshot after this one shows the card.
    await hold(PLAYFAB_ARCHIVE);
    await hold(GAME_FILE);
    try {
      await mainAction().click();
      const card = $('main [data-testid="download-card"]');
      await expect(card).toHaveText(expect.stringContaining(`Downloading ${newest}`));
      await expect(card).toHaveText(expect.stringContaining(GAME));
      await expect(mainAction()).not.toBeExisting();
      await expectHeaderFits("downloading", ["name", "options", "line", "tabs"]);
    } finally {
      // The app doesn't retry an APK that times out, so this hold ends with the test.
      await release(GAME_FILE);
    }
  });

  // Play turns on only once the game check finds the version and its launch files in place, so the wait can outlast
  // mocha's 60 s.
  it("finishes the download, launch files included, and turns it into Play", async function () {
    this.timeout(120_000);
    const { newest } = await mockState();
    await releaseOnceShown(OTHER_FILES, PLAYFAB_ARCHIVE);
    await waitForAction("Play", 90_000);
    const record = await downloadRecord();
    console.log(`download card labels: ${JSON.stringify(record.labels)}`);
    expect(record.bars).toBe(1);
    expect(record.actionBesideCard).toBe(false);
    expect(record.labels).toEqual([GAME, OTHER_FILES]);
    await expect($('main [data-testid="download-card"]')).not.toBeExisting();
    const folder = path.join(dataDir, "versions", newest);
    expect(existsSync(path.join(folder, "lib/arm64-v8a/libminecraftpe.so"))).toBe(true);
    await expect($('nav[aria-label="Library"]')).not.toHaveText(expect.stringContaining("Not downloaded"));
    await expect($("main")).not.toHaveText(expect.stringContaining("Not downloaded"));
    await expectHeaderFits("Play", ["name", "options", "picker", "action", "tabs"]);
  });

  it("placed each launch file with the mock's hash, reading 1.26.0.2's split only by ranges", async () => {
    const expected = expectedLaunchFiles();
    // Four graphics files, PlayFab, the mod and the libmaesdk substitute.
    expect(expected).toHaveLength(7);
    for (const { file, sha256: wanted } of expected) {
      const placed = path.join(dataDir, file);
      expect([file, existsSync(placed)]).toEqual([file, true]);
      expect([file, sha256(placed)]).toEqual([file, wanted]);
    }
    const { requests } = await mockState();
    for (const request of [
      `GET ${PLAYFAB_ARCHIVE}`,
      "GET /launch-files/mvk-angle.zip",
      "GET /launch-files/libmcpelauncher-updates.so",
    ]) {
      expect(requests).toContain(request);
    }
    const reads = requests.filter((line) => line.startsWith(SUBSTITUTE_SPLIT));
    console.log(`1.26.0.2 split reads:\n${reads.join("\n")}`);
    expect(reads.length).toBeGreaterThan(0);
    let read = 0;
    for (const line of reads) {
      const span = /^GET \/apk\/1\.26\.0\.2-split\.apk bytes=(\d+)-(\d+)$/.exec(line);
      expect([line, span !== null]).toEqual([line, true]);
      read += Number(span![2]) - Number(span![1]) + 1;
    }
    // The split pads its library with 20 MB, which only a whole-file read would fetch.
    expect(read).toBeLessThan(1024 * 1024);
    expect(requests.filter((line) => line.includes("1.26.0.2-base.apk"))).toEqual([]);
  });

  // The check that decided Play ran before the file went, so Play is still on; the launch checks again and refuses.
  it("refuses Play when the PlayFab file is missing, and offers Download in its place", async () => {
    rmSync(path.join(dataDir, PLAYFAB));
    await waitForAction("Play", 1_000);
    await mainAction().click();
    await waitForAction("Download");
    expect(thisRunsProcesses()).toEqual([]);
    expect(existsSync(path.join(dataDir, "game-running.json"))).toBe(false);
    await expect($("main")).not.toHaveText(expect.stringContaining("Not downloaded"));
    await expect($('nav[aria-label="Library"]')).not.toHaveText(expect.stringContaining("Not downloaded"));
  });

  it("downloads only the PlayFab archive again, then turns on Play", async function () {
    this.timeout(120_000);
    await waitForAction("Download");
    const before = (await mockState()).requests.length;
    await recordDownload();
    await hold(PLAYFAB_ARCHIVE);
    await mainAction().click();
    await releaseOnceShown(OTHER_FILES, PLAYFAB_ARCHIVE);
    await waitForAction("Play", 90_000);
    const fetched = (await mockState()).requests.slice(before);
    console.log(`requests for the missing launch file:\n${fetched.join("\n")}`);
    expect(fetched.filter((line) => /^GET \/(apk|launch-files)\//.test(line))).toEqual([
      `GET ${PLAYFAB_ARCHIVE}`,
    ]);
    const record = await downloadRecord();
    console.log(`download card labels: ${JSON.stringify(record.labels)}`);
    expect(record.card).toBe(true);
    expect(record.labels).toEqual([OTHER_FILES]);
    const playfab = expectedLaunchFiles().find(({ file }) => file === PLAYFAB);
    expect(sha256(path.join(dataDir, PLAYFAB))).toBe(playfab?.sha256);
  });

  it("sent nothing to another host and added no Keychain item", async () => {
    const state = await mockState();
    console.log(`mock requests:\n${state.requests.join("\n")}`);
    expect(state.foreign).toEqual([]);
    // Two explicit Accepts: the first terms, then the changed ones.
    expect(state.accept_tos).toBe(2);
    expect(state.requests.filter((line) => line === "POST /fdfe/acceptTos")).toHaveLength(2);
    for (const request of [
      "GET /signin",
      "POST /checkin",
      "POST /fdfe/acceptTos",
      "GET /fdfe/delivery",
      `GET ${GAME_FILE}`,
      "GET /apk/split.apk",
    ]) {
      expect(state.requests).toContain(request);
    }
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

// The shape of `security find-generic-password` attribute output, with made-up values.
const item = (modified: string) =>
  [
    'keychain: "/Users/example/Library/Keychains/login.keychain-db"',
    "version: 512",
    'class: "genp"',
    "attributes:",
    '    "acct"<blob>="fake-account@example.test"',
    '    "cdat"<timedate>=0x32303236313231373130303030305A00  "20261217100000Z\\000"',
    modified,
    '    "svce"<blob>="games.riftal.bmac.google"',
    "",
  ].join("\n");
const mdat = (time: string) => `    "mdat"<timedate>=0x00  "${time}Z\\000"`;

describe("the Keychain stamp", () => {
  it("keeps the exit code and the item's mdat line", () => {
    expect(keychainStamp(0, item(mdat("20261217100000")))).toBe('0|"mdat"<timedate>=0x00  "20261217100000Z\\000"');
    expect(keychainStamp(0, item(mdat("20261217100000")))).not.toBe(keychainStamp(0, item(mdat("20261218090000"))));
  });

  it("accepts no item", () => {
    expect(keychainStamp(44, "")).toBe("44|");
  });

  it("fails, without the output, when an item has no mdat line", () => {
    expect(() => keychainStamp(0, item(""))).toThrow(UNREADABLE);
    try {
      keychainStamp(0, item(""));
    } catch (error) {
      expect(String(error)).not.toContain("fake-account");
    }
  });
});
