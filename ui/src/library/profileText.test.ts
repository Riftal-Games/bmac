import { describe, expect, it } from "vitest";
import type { DownloadErrorKind } from "../ipc/versions";
import { downloadFailureLines, versionLine } from "./profileText";

describe("versionLine", () => {
  it("names an installed version alone", () => {
    expect(versionLine("1.21.72.01", ["1.21.72.01"])).toBe("1.21.72.01");
  });

  it("adds Not downloaded to a version that isn't installed", () => {
    expect(versionLine("1.21.80.03", ["1.21.72.01"])).toBe("1.21.80.03 · Not downloaded");
  });

  it("says No version when there is none", () => {
    expect(versionLine(null, [])).toBe("No version");
  });

  it("names only the version when the installed list is unknown", () => {
    expect(versionLine("1.21.80.03", null)).toBe("1.21.80.03");
  });

  it("says Downloading while the profile's version downloads", () => {
    expect(versionLine("1.21.80.03", ["1.21.72.01"], "1.21.80.03")).toBe("1.21.80.03 · Downloading");
    expect(versionLine("1.21.72.01", ["1.21.72.01"], "1.21.80.03")).toBe("1.21.72.01");
  });
});

// Every kind is listed, so a kind added to the wrapper fails to compile here until it has a line.
const expected: Record<DownloadErrorKind, string> = {
  network: "Couldn't download. Check your connection.",
  timed_out: "Couldn't download. Check your connection.",
  no_space: "Not enough space to download.",
  disk: "Download failed. Try again.",
  folder_unwritable: "Couldn't save the game. Restart your Mac and try again.",
  not_signed_in: "Sign in again to download.",
  store: "Sign in again to download.",
  not_offered: "Use the Google account that owns the game.",
  refused: "Google Play refused the download. Try again later.",
  busy: "Wait for the other download to finish.",
  terms_not_accepted: "Accept Google Play's terms to download.",
  terms_changed: "Accept Google Play's terms to download.",
  unknown_version: "Choose another version.",
  bad_name: "Choose another version.",
  already_installed: "Download failed. Try again.",
  check_failed: "Download failed. Try again.",
  not_checked_in: "Download failed. Try again.",
  unusable: "Download failed. Try again.",
  internal: "Download failed. Try again.",
  forbidden: "Download failed. Try again.",
  cancelled: "Download failed. Try again.",
  window: "Download failed. Try again.",
  unknown: "Download failed. Try again.",
};

describe("downloadFailureLines", () => {
  it.each(Object.entries(expected))("gives %s its player line", (kind, line) => {
    expect(downloadFailureLines[kind as DownloadErrorKind]).toBe(line);
  });

  it.each(Object.values(downloadFailureLines))("keeps %j short, with nothing technical and no retry", (line) => {
    expect(line.length).toBeLessThanOrEqual(60);
    expect(line).not.toMatch(/folder|token|keychain|file|bmac|retry|then/i);
  });

  it("claims a full disk only for the out-of-space kind", () => {
    const full = Object.entries(downloadFailureLines).filter(([, line]) => /space|full/i.test(line));
    expect(full.map(([kind]) => kind)).toEqual(["no_space"]);
  });

  it("never says a version can't be used", () => {
    expect(Object.values(downloadFailureLines).join(" ")).not.toMatch(/can't be used/);
  });
});
