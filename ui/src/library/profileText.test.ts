import { describe, expect, it } from "vitest";
import type { GameOutcome } from "../ipc/game";
import type { DownloadErrorKind } from "../ipc/versions";
import {
  createFailure,
  deleteFailure,
  deleteQuestion,
  downloadFailureLines,
  gameEndLines,
  launchFailure,
  nameProblem,
  playOffReason,
  renameFailure,
  versionLine,
} from "./profileText";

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

  it("says Playing while the profile's game runs", () => {
    expect(versionLine("1.21.72.01", ["1.21.72.01"], null, true)).toBe("1.21.72.01 · Playing");
    expect(versionLine("1.21.72.01", ["1.21.72.01"], null, false)).toBe("1.21.72.01");
  });
});

describe("playOffReason", () => {
  it("says a version bmac can't start can't be played yet", () => {
    expect(playOffReason("no_recipe")).toBe("This version can't be played yet");
  });

  it.each(["engine_missing", "files_missing", "files_wrong", "no_version", "not_installed"] as const)(
    "says playing isn't available yet for %s",
    (state) => {
      expect(playOffReason(state)).toBe("Playing isn't available yet");
    },
  );

  it("says Minecraft is already running while a game runs", () => {
    expect(playOffReason("playing")).toBe("Minecraft is already running");
  });
});

describe("gameEndLines", () => {
  const expectedEnds: Record<GameOutcome, string | null> = {
    quit: null,
    stopped: null,
    crashed: "The game closed unexpectedly",
    incompatible: "This version can't be played on this Mac",
  };

  it.each(Object.entries(expectedEnds))("gives %s the line %j", (outcome, line) => {
    expect(gameEndLines[outcome as GameOutcome]).toBe(line);
  });
});

describe("launchFailure", () => {
  it("asks for another profile when this one is gone", () => {
    expect(launchFailure("unknown_profile")).toBe("This profile no longer exists. Choose another profile.");
  });

  it.each(["disk", "forbidden", "unusable", "unknown"] as const)("asks to try again for %s", (kind) => {
    expect(launchFailure(kind)).toBe("Couldn't start the game. Try again.");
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
  refused: "Couldn't download. Try again later.",
  busy: "Busy right now. Try again in a moment.",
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

  // The failed event doesn't say whether Google Play or a launch-file host failed, so these name neither.
  it.each(["network", "refused", "check_failed", "unusable", "internal", "unknown"] as const)(
    "names no source for %s, which a launch-file host can cause too",
    (kind) => {
      expect(downloadFailureLines[kind]).not.toMatch(/google/i);
    },
  );

  it("never says a version can't be used", () => {
    expect(Object.values(downloadFailureLines).join(" ")).not.toMatch(/can't be used/);
  });
});

describe("nameProblem", () => {
  it("asks for a name when it is empty once trimmed", () => {
    expect(nameProblem("")).toBe("Enter a name");
    expect(nameProblem(" \t ")).toBe("Enter a name");
  });

  it("counts characters, not UTF-16 units, after trimming", () => {
    expect(nameProblem(`  ${"🙂".repeat(40)}  `)).toBeNull();
    expect(nameProblem("a".repeat(41))).toBe("Use 40 characters or fewer");
  });
});

describe("createFailure", () => {
  it("says what to do for each failure", () => {
    expect(createFailure("bad_profile_name")).toBe("Choose another name.");
    expect(createFailure("disk")).toBe("Couldn't create the profile. Check your Mac's free space, then try again.");
    expect(createFailure("unknown")).toBe("Couldn't create the profile. Try again.");
  });
});

describe("rename and delete lines", () => {
  it("asks only the delete question, with the name as given", () => {
    expect(deleteQuestion("Survival")).toBe("Delete Survival?");
  });

  it("asks for another name when the backend refuses one, and offers a retry otherwise", () => {
    expect(renameFailure("bad_profile_name")).toBe("Choose another name.");
    expect(renameFailure("unknown")).toBe("Couldn't rename the profile. Try again.");
  });

  it("names the one-profile rule when the backend meets it, and offers a retry otherwise", () => {
    expect(deleteFailure("last_profile")).toBe("Keep at least one profile.");
    expect(deleteFailure("disk")).toBe("Couldn't delete the profile. Try again.");
  });
});
