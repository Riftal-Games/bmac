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
  it("shows the version from launcher-core", async () => {
    const badge = $('[data-testid="app-version"]');
    await badge.waitForDisplayed({ timeout: 20_000 });
    await expect(badge).toHaveText(`v${workspaceVersion()}`);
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
