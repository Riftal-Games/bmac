import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { browser, $, expect } from "@wdio/globals";
import { whyNotDrawing } from "../drawing";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

function workspaceVersion(): string {
  const cargo = readFileSync(path.join(root, "Cargo.toml"), "utf8");
  const match = /\[workspace\.package\][^[]*?version\s*=\s*"([^"]+)"/.exec(cargo);
  if (!match?.[1]) throw new Error("workspace.package.version not found in Cargo.toml");
  return match[1];
}

describe("app version", () => {
  // The next spec file drives the same app window and starts from the first profile.
  after(async () => {
    const first = $('nav[aria-label="Library"] [role="group"] button');
    await first.click();
    await expect(first).toHaveAttribute("aria-current", "page");
  });

  it("shows the version from launcher-core in Settings", async () => {
    const settings = $('nav[aria-label="Library"]').$("button=Settings");
    await settings.waitForClickable({ timeout: 20_000 });
    await settings.click();
    await expect(settings).toHaveAttribute("aria-current", "page");
    const version = $('[data-testid="app-version"]');
    await version.waitForDisplayed({ timeout: 20_000 });
    await expect(version).toHaveText(`bmac ${workspaceVersion()}`);
  });

  it("rejects an unknown backend command", async () => {
    const outcome = await browser.tauri.execute(async ({ core }) => {
      try {
        await core.invoke("no_such_command");
        return "resolved";
      } catch {
        return "rejected";
      }
    });
    expect(outcome).toBe("rejected");
  });
});

describe("the app's window under test", () => {
  it("stays above normal windows, so none covers it and stops it drawing", async () => {
    const onTop = await browser.tauri.execute(({ core }) =>
      core.invoke("plugin:window|is_always_on_top", { label: "main" }),
    );
    expect(onTop).toBe(true);
    expect(await whyNotDrawing()).toBeNull();
  });

  it("is reported when it draws no frame", async () => {
    await browser.execute(() => {
      const page = window as unknown as { realFrame?: typeof requestAnimationFrame };
      page.realFrame = window.requestAnimationFrame;
      window.requestAnimationFrame = () => 0;
    });
    try {
      expect(await whyNotDrawing(200)).toContain("the app's window stopped drawing: no frame in 0.2 s");
    } finally {
      await browser.execute(() => {
        window.requestAnimationFrame = (window as unknown as { realFrame: typeof requestAnimationFrame }).realFrame;
      });
    }
    expect(await whyNotDrawing()).toBeNull();
  });
});
