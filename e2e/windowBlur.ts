import { browser } from "@wdio/globals";

type Page = { ignoreBlur?: (event: Event) => void; beforeReload?: boolean };

/** Runs `ready` in the page until it returns true, through a page that is loading or being replaced. */
async function waitForPage(ready: () => boolean, timeoutMsg: string) {
  const { script } = await browser.getTimeouts();
  // A script that runs as the page is replaced never answers, and by default the driver waits 30 s for it.
  await browser.setTimeout({ script: 2_000 });
  try {
    await browser.waitUntil(
      async () => {
        try {
          return await browser.execute(ready);
        } catch {
          return false;
        }
      },
      { timeout: 30_000, timeoutMsg },
    );
  } finally {
    await browser.setTimeout({ script });
  }
}

/**
 * Keeps the app's page from hearing that its window lost the focus: Radix closes an open menu or list then, so any
 * window that comes to the front would fail the spec. Each new page needs it again. A capture listener on the window
 * runs before Radix's. An element's own blur is let through.
 */
export const ignoreWindowBlur = () =>
  waitForPage(() => {
    if (!document.querySelector("#root > *")) return false;
    const page = window as unknown as Page;
    page.ignoreBlur ??= (event) => {
      if (event.target === window) event.stopImmediatePropagation();
    };
    window.addEventListener("blur", page.ignoreBlur, true);
    return true;
  }, "the app's page never loaded, so its window's blur is not ignored");

/** Lets the page hear its window's blur, as it does outside E2E runs, until the next `ignoreWindowBlur`. */
export const heedWindowBlur = () =>
  browser.execute(() => {
    const { ignoreBlur } = window as unknown as Page;
    if (ignoreBlur) window.removeEventListener("blur", ignoreBlur, true);
  });

/** Sends the blur the window gets when another one comes to the front. */
export const sendWindowBlur = () =>
  browser.execute(() => {
    window.dispatchEvent(new FocusEvent("blur"));
  });

/** Reloads the page and waits for the library. Specs reload with this alone, as a new page hears its window's blur. */
export async function reloadPage() {
  // The mark is gone once the new page is there.
  await browser.execute(() => {
    (window as unknown as Page).beforeReload = true;
    location.reload();
  });
  await waitForPage(
    () =>
      !(window as unknown as Page).beforeReload &&
      document.querySelector('nav[aria-label="Library"] [role="group"] button') !== null,
    "the page never came back after a reload",
  );
  await ignoreWindowBlur();
}
