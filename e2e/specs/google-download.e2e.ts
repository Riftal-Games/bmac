import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import { browser, $, expect } from "@wdio/globals";
import { keychainStamp, keychainState, UNREADABLE } from "../keychain";

// Set by wdio.conf.ts, which starts the mock (crates/launcher-core/examples/mock_google.rs) and the data folder.
const mockUrl = process.env.BMAC_E2E_MOCK_URL ?? "";
const dataDir = process.env.BMAC_E2E_DATA_DIR ?? "";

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

describe("Google sign-in, terms and download against the local mock", () => {
  before(() => {
    expect(mockUrl).toMatch(/^http:\/\/localhost:\d+$/);
    expect(dataDir).not.toBe("");
  });

  it("signs in through the fake sign-in page", async () => {
    const signIn = $("button=Sign in with Google");
    await signIn.waitForClickable({ timeout: 20_000 });
    const main = await browser.getWindowHandle();
    const { email } = await mockState();
    await signIn.click();
    // The WebDriver may follow the sign-in window while it is open, and that window closes itself. Once only one
    // window is left it is the app's, so the driver goes back to it and looks for the signed-in e-mail there.
    await browser.waitUntil(
      async () => {
        try {
          if ((await browser.getWindowHandles()).length !== 1) return false;
          await browser.switchToWindow(main);
          return await $(`span=${email}`).isDisplayed();
        } catch {
          return false;
        }
      },
      { timeout: 30_000, timeoutMsg: "the main window never showed the signed-in e-mail" },
    );
    await expect($(`span=${email}`)).toBeDisplayed();
  });

  it("shows Google Play's terms and sends acceptTos only on Accept", async () => {
    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed({ timeout: 30_000 });
    await expect(dialog.$('[aria-label="Terms from Google"]')).toHaveText(
      expect.stringContaining("Fake Google Play terms"),
    );
    const accept = dialog.$("button=Accept");
    await expect(accept).toHaveAttribute("aria-disabled", "false");
    expect((await mockState()).accept_tos).toBe(0);

    await accept.click();
    await expect($("span=Google Play's terms accepted")).toBeDisplayed({ wait: 30_000 });
    expect((await mockState()).accept_tos).toBe(1);
  });

  it("downloads the newest listed version and shows its folder", async () => {
    const { newest } = await mockState();
    const download = $(`button[aria-label="Download ${newest}"]`);
    await download.waitForEnabled({ timeout: 30_000 });
    // The list is newest first, so the first Download button is the newest version's.
    await expect($('button[aria-label^="Download "]')).toHaveAttribute("aria-label", `Download ${newest}`);

    await download.click();
    const folder = path.join(dataDir, "versions", newest);
    await expect($("[data-panel] code")).toHaveText(folder, { wait: 60_000 });
    expect(existsSync(path.join(folder, "lib/arm64-v8a/libminecraftpe.so"))).toBe(true);
  });

  // Writes to the system clipboard, so it runs only when asked for.
  it("copies the path to the clipboard (BMAC_CHECK_CLIPBOARD=1)", async function () {
    if (process.env.BMAC_CHECK_CLIPBOARD !== "1") this.skip();
    const { newest } = await mockState();
    await $("button*=Copy path").click();
    const announcer = $('[data-testid="download-announcer"]');
    await browser.waitUntil(async () => /cop/i.test(String(await announcer.getProperty("textContent"))));
    console.log(`Copy path announced: ${String(await announcer.getProperty("textContent"))}`);
    expect(execFileSync("pbpaste").toString()).toBe(path.join(dataDir, "versions", newest));
  });

  // The mock's toc keeps sending the accepted terms, as Google's does; only other terms bring the screen back.
  it("shows the terms again, sending nothing, when Google changes them", async () => {
    const { older } = await mockState();
    await fetch(`${mockUrl}/__mock/change-terms`, { method: "POST" });
    const download = $(`button[aria-label="Download ${older}"]`);
    await download.waitForEnabled({ timeout: 30_000 });
    await download.click();

    const dialog = $('[role="dialog"]');
    await dialog.waitForDisplayed({ timeout: 30_000 });
    await expect(dialog.$('[aria-label="Terms from Google"]')).toHaveText(
      expect.stringContaining("Changed fake Google Play terms"),
    );
    expect((await mockState()).accept_tos).toBe(1);

    await dialog.$("button=Accept").click();
    await expect($("span=Google Play's terms accepted")).toBeDisplayed({ wait: 30_000 });
    expect((await mockState()).accept_tos).toBe(2);
  });

  it("sent nothing to another host and added no Keychain item", async () => {
    const state = await mockState();
    console.log(`mock requests:\n${state.requests.join("\n")}`);
    expect(state.foreign).toEqual([]);
    for (const request of [
      "GET /signin",
      "POST /checkin",
      "POST /fdfe/acceptTos",
      "GET /fdfe/delivery",
      "GET /apk/base.apk",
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
