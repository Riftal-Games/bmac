import { browser } from "@wdio/globals";

/**
 * Why the app's window isn't drawing, or null when it drew a frame within `wait` ms. WebKit draws no frames in a
 * window macOS reports as hidden, such as one that another window covers. Animations then never end, so a wait for
 * one times out with an error that doesn't name the cause.
 */
export async function whyNotDrawing(wait = 5_000): Promise<string | null> {
  const visibility = await browser.executeAsync((limit: number, done: (state: string | null) => void) => {
    const timer = setTimeout(() => done(document.visibilityState), limit);
    requestAnimationFrame(() => {
      clearTimeout(timer);
      done(null);
    });
  }, wait);
  if (visibility === null) return null;
  return (
    `the app's window stopped drawing: no frame in ${wait / 1_000} s, and WebKit reports the page as ${visibility}. ` +
    "A window that covers it completely does this"
  );
}

// Each spec file runs in its own process, so a stall ends the file it happened in and no other.
let stalled = false;

/** Rewrites a failed test's error when the window has stopped drawing, so the report names the cause. */
export async function explainStall(error: Error) {
  const reason = await whyNotDrawing();
  if (!reason) return;
  stalled = true;
  const original = error.message;
  error.message = `${reason}. The test failed with: ${original}`;
  error.stack = error.stack?.replace(original, () => error.message);
}

/**
 * Runs before every test of every spec: fails when the window isn't drawing, which skips the rest of the file. After
 * a test that already failed with that reason, the rest is skipped with no second failure.
 */
export async function requireDrawing(this: Mocha.Context) {
  if (stalled) this.skip();
  const reason = await whyNotDrawing();
  if (reason) throw new Error(reason);
}
