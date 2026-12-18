import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { browser, $, expect } from "@wdio/globals";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

function workspaceVersion(): string {
  const cargo = readFileSync(path.join(root, "Cargo.toml"), "utf8");
  const match = /\[workspace\.package\][^[]*?version\s*=\s*"([^"]+)"/.exec(cargo);
  if (!match?.[1]) throw new Error("workspace.package.version not found in Cargo.toml");
  return match[1];
}

describe("app version", () => {
  // The next spec file drives the same app window and starts from Get the game.
  after(async () => {
    const getTheGame = $('nav[aria-label="Library"]').$("button=Get the game");
    await getTheGame.click();
    await expect(getTheGame).toHaveAttribute("aria-current", "page");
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
