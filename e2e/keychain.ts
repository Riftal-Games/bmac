import { spawnSync } from "node:child_process";

export const UNREADABLE = "the Keychain check found bmac's Google item but couldn't read its modification date";

/**
 * The lookup's exit code and the item's `"mdat"` (modified) line, from the attribute list `security` prints on
 * stdout. An item found without that line throws rather than falling back to the exit code alone; the message never
 * holds the output, which may name the account.
 */
export function keychainStamp(status: number | null, stdout: string): string {
  const modified = stdout
    .split("\n")
    .map((line) => line.trim())
    .find((line) => line.startsWith('"mdat"'));
  if (status === 0 && !modified) throw new Error(UNREADABLE);
  return `${status}|${modified ?? ""}`;
}

/**
 * Looks up bmac's one item by service and account (ADR-006 decision 10) with no `-w` or `-g`, so no secret is read.
 * Nothing is printed.
 */
export function keychainState(): string {
  const lookup = spawnSync("security", ["find-generic-password", "-s", "games.riftal.bmac.google", "-a", "account"], {
    encoding: "utf8",
  });
  return keychainStamp(lookup.status, lookup.stdout);
}
