import { chmodSync, mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { browser, expect } from "@wdio/globals";
import {
  arrowTo,
  checked,
  dataDir,
  DEFAULT_LABEL,
  expectClosed,
  handover,
  openSheet,
  otherProfiles,
  profilesText,
  radios,
  screenshot,
  selectProfile,
  sheet,
  storedProfile,
  type Handover,
} from "../windowSize";

// window-size-relaunch.e2e.ts follows: wdio.conf.ts quits the app once this file's session has ended, and the Tauri
// service starts it again for the next spec file.
describe("The Window size sheet", () => {
  let label = "";
  let window_: Handover["window"];

  before(async () => {
    expect(dataDir).not.toBe("");
    mkdirSync(path.join(import.meta.dirname, "../screenshots"), { recursive: true });
    await selectProfile("Default");
  });

  it("window size: opens by keyboard with the default chosen, and picks a size", async () => {
    expect(storedProfile("Default").window).toBeNull();
    await openSheet();
    let offered = (await radios()).map((radio) => radio.label);
    console.log(`window size: this screen is offered ${JSON.stringify(offered)}`);
    expect(await checked()).toEqual([DEFAULT_LABEL]);
    if (offered.length === 1) {
      // A screen with room for the default only has nothing else to pick, so the page is told the screen is larger.
      console.log("window size: no larger size fits this screen; reporting 2560 x 1600 points to the page");
      await browser.keys("Escape");
      await expectClosed();
      await browser.execute(() => {
        Object.defineProperty(window.screen, "availWidth", { configurable: true, get: () => 2560 });
        Object.defineProperty(window.screen, "availHeight", { configurable: true, get: () => 1600 });
      });
      await openSheet();
      offered = (await radios()).map((radio) => radio.label);
    }
    expect(offered[0]).toBe(DEFAULT_LABEL);
    expect(offered.length).toBeGreaterThan(1);
    label = offered.at(-1)!;
    const [width, height] = label.split(" × ").map(Number) as [number, number];
    window_ = { width, height };

    await arrowTo(label);
    // Choosing writes nothing until it is saved.
    expect(storedProfile("Default").window).toBeNull();
    await screenshot("picked");
    await browser.keys("Enter");
    await expectClosed();

    const stored = storedProfile("Default");
    console.log(`window size: profiles.json after picking ${label}: ${profilesText().trim()}`);
    expect(stored.window).toEqual(window_);
    // No other profile takes the size.
    expect(otherProfiles("Default").filter((profile) => profile.window !== null)).toEqual([]);
  });

  it("window size: Escape on another choice writes nothing", async () => {
    const before = profilesText();
    await openSheet();
    expect(await checked()).toEqual([label]);
    await arrowTo(DEFAULT_LABEL);
    await browser.keys("Escape");
    await expectClosed();
    expect(profilesText()).toBe(before);
    await openSheet();
    expect(await checked()).toEqual([label]);
    await browser.keys("Escape");
    await expectClosed();
  });

  it("window size: a data folder that can't be written keeps the sheet open with one line", async () => {
    const before = profilesText();
    await openSheet();
    await arrowTo(DEFAULT_LABEL);
    chmodSync(dataDir, 0o500);
    try {
      await browser.keys("Enter");
      const line = sheet().$('[role="alert"]');
      await line.waitForDisplayed({ timeout: 10_000 });
      await expect(line).toHaveText("Couldn't save the size. Check your Mac's free space, then try again.");
      await screenshot("unwritable");
      expect(profilesText()).toBe(before);
    } finally {
      chmodSync(dataDir, 0o700);
    }
    await browser.keys("Escape");
    await expectClosed();
    expect(profilesText()).toBe(before);
  });

  it("window size: picking the default again writes null", async () => {
    await openSheet();
    await arrowTo(DEFAULT_LABEL);
    await browser.keys("Enter");
    await expectClosed();
    const stored = storedProfile("Default");
    console.log(`window size: profiles.json after picking the default: ${profilesText().trim()}`);
    expect(Object.keys(stored)).toContain("window");
    expect(stored.window).toBeNull();
  });

  it("window size: picks the size again, for the relaunch", async () => {
    await openSheet();
    await arrowTo(label);
    await browser.keys("Enter");
    await expectClosed();
    expect(storedProfile("Default").window).toEqual(window_);
  });

  it("window size: marks this page and leaves the size for the relaunch", async () => {
    await browser.execute(() => {
      (window as unknown as { beforeRelaunch: boolean }).beforeRelaunch = true;
    });
    writeFileSync(handover(), JSON.stringify({ label, window: window_ } satisfies Handover));
  });
});
