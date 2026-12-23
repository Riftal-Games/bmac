import { existsSync, readFileSync } from "node:fs";
import { browser, expect } from "@wdio/globals";
import {
  checked,
  expectClosed,
  expectMenuOutlivesBlur,
  handover,
  openSheet,
  profilesText,
  quitPidFile,
  screenshot,
  selectProfile,
  storedProfile,
  type Handover,
} from "../windowSize";

describe("The window size after a relaunch", () => {
  it("window size: is still selected, and in profiles.json, in the app started again", async () => {
    if (!existsSync(handover())) throw new Error("window-size.e2e.ts has to run first, in the same run");
    const before = JSON.parse(readFileSync(handover(), "utf8")) as Handover;
    // The first run's app has quit, so this page is a new process's.
    const quit = Number(readFileSync(quitPidFile(), "utf8"));
    expect(() => process.kill(quit, 0)).toThrow();
    expect(await browser.execute(() => "beforeRelaunch" in window)).toBe(false);

    expect(storedProfile("Default").window).toEqual(before.window);
    const file = profilesText();
    await selectProfile("Default");
    await openSheet();
    expect(await checked()).toEqual([before.label]);
    await screenshot("after-relaunch");
    // Saving the size already saved closes the sheet and writes nothing.
    await browser.keys("Enter");
    await expectClosed();
    expect(profilesText()).toBe(file);
  });

  it("window blur: leaves an open menu open in the app started again", expectMenuOutlivesBlur);
});
