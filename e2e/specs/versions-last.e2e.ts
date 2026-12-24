import { existsSync } from "node:fs";
import { browser, $, expect } from "@wdio/globals";
import { dataDir, storedProfile } from "../windowSize";
import {
  askToDelete,
  buttonFocus,
  confirmDelete,
  expectDialogGone,
  expectFocus,
  expectNoList,
  expectRows,
  headingFocus,
  idle,
  makeVersion,
  openSettings,
  reloadToSettings,
  screenshot,
  setAsideMadeVersions,
  snapshot,
  versionDir,
  versionsDir,
} from "../versions";

// Runs before google-download.e2e.ts, so that the made-up versions are the only installed ones and the last can go.
const NEWER = "99.0.100.01";
const OLDER = "99.0.9.01";

describe("Deleting game versions in Settings, down to none", () => {
  before(() => {
    expect(dataDir).not.toBe("");
    expect(existsSync(versionsDir())).toBe(false);
  });

  // google-download.e2e.ts starts from an empty installed list and the first profile.
  after(async () => {
    setAsideMadeVersions();
    await reloadToSettings();
    await $('nav[aria-label="Library"] [role="group"] button').click();
    await expect($("main h1")).toHaveText("Default");
  });

  it("versions: with none installed the section has Import and no list", async () => {
    await openSettings();
    await $('[data-testid="app-version"]').waitForDisplayed({ timeout: 20_000 });
    await expectNoList();
    // Stored before any version folder exists, so Default holds none of the made-up ones.
    expect(storedProfile("Default").version).toBe(null);
  });

  it("versions: deleting the bottom row moves focus to the row above", async () => {
    makeVersion(OLDER);
    makeVersion(NEWER);
    await reloadToSettings();
    await expectRows([idle(NEWER), idle(OLDER)]);
    const kept = snapshot(versionDir(NEWER));

    await askToDelete(OLDER);
    await confirmDelete(OLDER);
    await expectDialogGone();
    await expectRows([idle(NEWER)]);
    await expectFocus(buttonFocus(NEWER));
    expect(existsSync(versionDir(OLDER))).toBe(false);
    expect(snapshot(versionDir(NEWER))).toEqual(kept);
  });

  it("versions: deleting the last one takes the list away and focuses the heading", async () => {
    await askToDelete(NEWER);
    await browser.keys("Escape");
    await expectDialogGone();
    await expectFocus(buttonFocus(NEWER));
    expect(existsSync(versionDir(NEWER))).toBe(true);

    await askToDelete(NEWER);
    await confirmDelete(NEWER);
    await expectDialogGone();
    await expectNoList();
    await expectFocus(headingFocus);
    expect(existsSync(versionDir(NEWER))).toBe(false);
    await expect($('[data-testid="app-version"]')).toBeDisplayed();
    await screenshot("none-left");
  });
});
