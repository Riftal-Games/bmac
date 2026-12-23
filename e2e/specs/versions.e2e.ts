import { spawn, spawnSync } from "node:child_process";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  readdirSync,
  renameSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { dataDir, profilesText, selectProfile, type StoredProfile } from "../windowSize";
import {
  alerts,
  askToDelete,
  buttonFocus,
  confirmDelete,
  deleteButton,
  dialog,
  expectDialogGone,
  expectFocus,
  expectRows,
  idle,
  makeVersion,
  openSettings,
  reloadToSettings,
  screenshot,
  setAsideMadeVersions,
  snapshot,
  versionDir,
  versionsDir,
  type Row,
} from "../versions";

// Needs the sign-in and the installed version that google-download.e2e.ts leaves, which it never deletes.
const gameClient = process.env.BMAC_E2E_GAME_CLIENT ?? "";
const fakeGame = process.env.BMAC_E2E_FAKE_GAME ?? "";

// Newest first by number, which is not their order as text. The downloaded version sorts between THIRD and OLDEST.
const NEWEST = "99.0.100.01";
const MIDDLE = "99.0.9.01";
const THIRD = "99.0.2.01";
const OLDEST = "0.0.1.01";
const USERS = ["Uses middle", "Also uses middle"];
const STOP_FIRST = "Stop the game first";
const REFUSED = `Couldn't delete ${NEWEST}. Restart your Mac and try again.`;

const profilesFile = () => path.join(dataDir, "profiles.json");
const runFolder = (name: string) => path.join(dataDir, "game-run", name);

const sidebarLines = () =>
  browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll('nav[aria-label="Library"] [role="group"] button')].map((button) => [
        document.getElementById(button.getAttribute("aria-labelledby") ?? "")?.textContent ?? "",
        document.getElementById(button.getAttribute("aria-describedby") ?? "")?.textContent ?? "",
      ]),
    ),
  );

const mainAction = () => $("main button[data-main-action]");

async function waitForMain(label: string) {
  await browser.waitUntil(
    () =>
      browser.execute((wanted) => {
        const button = document.querySelector("main button[data-main-action]");
        return button?.textContent === wanted && !button.hasAttribute("aria-disabled");
      }, label),
    { timeout: 40_000, timeoutMsg: `the main action never became an enabled ${label}` },
  );
}

const thisRunsGames = () =>
  spawnSync("pgrep", ["-f", "--", dataDir], { encoding: "utf8" }).stdout.split("\n").filter(Boolean).map(Number);

function useClient(target: string) {
  const next = `${gameClient}.next`;
  rmSync(next, { force: true });
  symlinkSync(target, next);
  renameSync(next, gameClient);
}

/**
 * Holds the lock a delete takes before it touches a version, as another bmac would, so that the app's call stays
 * running until the returned function lets go.
 */
async function holdDeletes() {
  const holder = spawn(
    "/usr/bin/lockf",
    ["-k", path.join(dataDir, ".game-running.lock"), "/bin/sh", "-c", "echo held; exec cat"],
    { stdio: ["pipe", "pipe", "inherit"] },
  );
  await new Promise<void>((resolve, reject) => {
    holder.stdout.once("data", () => resolve());
    holder.once("exit", (code) => reject(new Error(`lockf exited with ${code}`)));
  });
  const exited = new Promise((resolve) => holder.once("exit", resolve));
  return async () => {
    holder.stdin.end();
    await exited;
  };
}

describe("Deleting game versions in Settings", () => {
  let downloaded = "";
  let profilesBefore = "";
  let release: (() => Promise<void>) | null = null;
  let locked: number | null = null;

  const unlock = () => {
    if (locked !== null) chmodSync(versionsDir(), locked);
    locked = null;
  };

  before(async () => {
    for (const value of [dataDir, gameClient, fakeGame]) expect(value).not.toBe("");
    useClient(fakeGame);
    expect(thisRunsGames()).toEqual([]);
    await selectProfile("Default");
    await waitForMain("Play");

    const installed = readdirSync(versionsDir()).filter((name) => !name.startsWith("."));
    expect(installed).toHaveLength(1);
    downloaded = installed[0]!;
    for (const name of [OLDEST, THIRD, NEWEST, MIDDLE]) makeVersion(name);
    // A run folder as a launch leaves it, with a link into a version that stays.
    mkdirSync(runFolder(MIDDLE), { recursive: true });
    writeFileSync(path.join(runFolder(MIDDLE), "made-up"), "e2e");
    symlinkSync(versionDir(THIRD), path.join(runFolder(MIDDLE), "linked"));

    profilesBefore = profilesText();
    const store = JSON.parse(profilesBefore) as { next_id: number; profiles: StoredProfile[] };
    for (const name of USERS) {
      store.profiles.push({ id: `p${store.next_id++}`, name, version: MIDDLE, window: null });
    }
    writeFileSync(profilesFile(), JSON.stringify(store));
    await reloadToSettings();
  });

  // library.e2e.ts starts from Default alone, the downloaded version alone and no game.
  after(async () => {
    unlock();
    await release?.();
    for (const pid of thisRunsGames()) {
      try {
        process.kill(pid, "SIGKILL");
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== "ESRCH") throw error;
      }
    }
    if (profilesBefore) writeFileSync(profilesFile(), profilesBefore);
    setAsideMadeVersions();
    await reloadToSettings();
    await selectProfile("Default");
  });

  const all = () => [NEWEST, MIDDLE, THIRD, downloaded, OLDEST];

  it("versions: lists the installed versions newest first", async () => {
    await expectRows(all().map(idle));
    for (const name of USERS) expect((await sidebarLines())[name]).toBe(MIDDLE);
    await screenshot("list");
  });

  it("versions: Cancel and Escape delete nothing", async () => {
    const before = snapshot(versionsDir());

    await askToDelete(MIDDLE);
    await screenshot("dialog");
    await dialog().$("button=Cancel").click();
    await expectDialogGone();
    await expectFocus(buttonFocus(MIDDLE));

    await askToDelete(MIDDLE);
    await browser.keys("Escape");
    await expectDialogGone();
    await expectFocus(buttonFocus(MIDDLE));

    await expectRows(all().map(idle));
    expect(snapshot(versionsDir())).toEqual(before);
    expect(existsSync(runFolder(MIDDLE))).toBe(true);
  });

  it("versions: deletes a middle one, and only it, with its row busy meanwhile", async () => {
    const kept = [NEWEST, THIRD, downloaded, OLDEST];
    const folders = () => Object.fromEntries(kept.map((name) => [name, snapshot(versionDir(name))]));
    const before = folders();
    const lines = await sidebarLines();

    release = await holdDeletes();
    await askToDelete(MIDDLE);
    await confirmDelete(MIDDLE);
    await expectDialogGone();
    const busy: Row = { name: MIDDLE, label: `Deleting ${MIDDLE}`, off: true, busy: true, reason: null };
    await expectRows(all().map((name) => (name === MIDDLE ? busy : { ...idle(name), off: true })));
    expect(existsSync(versionDir(MIDDLE))).toBe(true);
    await screenshot("deleting");
    await release();
    release = null;

    await expectRows(kept.map(idle));
    await expectFocus(buttonFocus(THIRD));
    expect(existsSync(versionDir(MIDDLE))).toBe(false);
    expect(existsSync(runFolder(MIDDLE))).toBe(false);
    expect(readdirSync(versionsDir()).filter((name) => !name.startsWith(".")).sort()).toEqual([...kept].sort());
    expect(folders()).toEqual(before);
    expect(await alerts()).toEqual([]);
    await browser.waitUntil(async () => (await sidebarLines())[USERS[1]!] === `${MIDDLE} · Not downloaded`, {
      timeout: 10_000,
      timeoutMsg: "the profiles that use the deleted version never said Not downloaded",
    });
    expect(await sidebarLines()).toEqual(
      Object.fromEntries(
        Object.entries(lines).map(([name, line]) => [
          name,
          USERS.includes(name) ? `${MIDDLE} · Not downloaded` : line,
        ]),
      ),
    );
    await screenshot("after-delete");
  });

  it("versions: an unwritable versions folder shows one line, removes nothing, and the line goes", async () => {
    const before = snapshot(versionsDir());
    const shown = [NEWEST, THIRD, downloaded, OLDEST];
    locked = statSync(versionsDir()).mode & 0o777;
    chmodSync(versionsDir(), 0o500);
    try {
      await askToDelete(NEWEST);
      await confirmDelete(NEWEST);
      await expectDialogGone();
      await browser.waitUntil(async () => (await alerts()).length > 0, {
        timeout: 15_000,
        timeoutMsg: "the refused delete showed no line",
      });
      expect(await alerts()).toEqual([REFUSED]);
      await expectRows(shown.map(idle));
      expect(snapshot(versionsDir())).toEqual(before);
      await screenshot("refused");
    } finally {
      unlock();
    }

    await selectProfile("Default");
    await openSettings();
    await expectRows(shown.map(idle));
    expect(await alerts()).toEqual([]);
  });

  it("versions: Delete is off while the game runs, and back after Stop", async () => {
    const shown = [NEWEST, THIRD, downloaded, OLDEST];
    const before = snapshot(versionsDir());
    await selectProfile("Default");
    await waitForMain("Play");
    await mainAction().click();
    await waitForMain("Stop");
    expect(thisRunsGames()).toHaveLength(1);

    await openSettings();
    await expectRows(shown.map((name) => ({ ...idle(name), off: true, reason: STOP_FIRST })));
    await screenshot("off-while-playing");
    await deleteButton(THIRD).click();
    // A dialog would be up by the time the page has drawn twice.
    await browser.execute(
      () => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
    );
    await expect(dialog()).not.toBeExisting();
    expect(snapshot(versionsDir())).toEqual(before);

    await selectProfile("Default");
    await mainAction().click();
    await waitForMain("Play");
    await browser.waitUntil(() => thisRunsGames().length === 0, {
      timeout: 15_000,
      timeoutMsg: "the game was still running after Stop",
    });
    await openSettings();
    await expectRows(shown.map(idle));
  });
});
