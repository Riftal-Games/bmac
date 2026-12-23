import { $ } from "@wdio/globals";
import { heedWindowBlur, ignoreWindowBlur, reloadPage, sendWindowBlur } from "../windowBlur";
import { expectMenuOutlivesBlur, openOptions, selectProfile } from "../windowSize";

// window-size-relaunch.e2e.ts checks the same in the app started again.
describe("Another window that comes to the front", () => {
  before(() => selectProfile("Default"));

  it("window blur: leaves an open menu open", expectMenuOutlivesBlur);

  it("window blur: leaves an open menu open after a reload", async () => {
    await reloadPage();
    await selectProfile("Default");
    await expectMenuOutlivesBlur();
  });

  it("window blur: closes the menu when the page hears it, as in the app itself", async () => {
    await openOptions();
    await heedWindowBlur();
    try {
      await sendWindowBlur();
      await $('[role="menu"]').waitForExist({ reverse: true, timeout: 5_000 });
    } finally {
      await ignoreWindowBlur();
    }
  });
});
