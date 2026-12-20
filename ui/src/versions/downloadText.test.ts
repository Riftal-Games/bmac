import { describe, expect, it } from "vitest";
import * as downloadText from "./downloadText";
import { fileLabel, OTHER_FILES, overall, progressText } from "./downloadText";

describe("fileLabel", () => {
  it.each(["playfab", "graphics", "mod", "libmaesdk"])("labels the launch file %s as other files", (id) => {
    expect(fileLabel(id)).toBe("Other files");
    expect(OTHER_FILES).toBe("Other files");
  });

  it("calls the base APK the game and the install pack the asset pack", () => {
    expect(fileLabel("base.apk")).toBe("Game");
    expect(fileLabel("split_install_pack.apk")).toBe("Asset pack");
  });

  it("drops .apk from any other APK's name", () => {
    expect(fileLabel("split_config.arm64_v8a.apk")).toBe("split_config.arm64_v8a");
  });

  it("passes an unknown source id through as it is", () => {
    expect(fileLabel("shaders")).toBe("shaders");
  });

  it("matches the launch-file ids and APK names exactly", () => {
    expect(fileLabel("PlayFab")).toBe("PlayFab");
    expect(fileLabel("mod.apk")).toBe("mod");
    expect(fileLabel("Base.apk")).toBe("Base");
  });
});

describe("overall", () => {
  const files = [
    { file: "base.apk", done: 50, total: 200 },
    { file: "split_install_pack.apk", done: 10, total: 500 },
    { file: "playfab", done: 5, total: 20 },
  ];

  it("adds every file's bytes against the planned total", () => {
    expect(overall(files, 770)).toEqual({ done: 65, total: 770 });
  });

  it("falls back to the sum of the known file totals with no planned total", () => {
    expect(overall(files, null)).toEqual({ done: 65, total: 720 });
  });

  it("never counts less than the files already known, should the plan undercount", () => {
    expect(overall(files, 600)).toEqual({ done: 65, total: 720 });
  });

  it("is empty before any file reports or a plan arrives", () => {
    expect(overall([], null)).toEqual({ done: 0, total: 0 });
  });
});

describe("progressText", () => {
  it("reads as done of total", () => {
    expect(progressText(120_000_000, 770_000_000)).toBe("120 MB of 770 MB");
  });
});

describe("the per-file list", () => {
  it("is gone, with the downloads folder and the clipboard result", () => {
    expect(Object.keys(downloadText)).not.toContain("fileRows");
    expect(Object.keys(downloadText)).not.toContain("downloadsFolder");
  });
});
