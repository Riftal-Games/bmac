import { describe, expect, it } from "vitest";
import { fileLabel, fileRows, OTHER_FILES } from "./downloadText";

describe("fileLabel", () => {
  it.each(["playfab", "graphics", "mod", "libmaesdk"])("labels the launch file %s as other files", (id) => {
    expect(fileLabel(id)).toBe("Other files");
    expect(OTHER_FILES).toBe("Other files");
  });

  it("keeps an APK's name", () => {
    expect(fileLabel("base.apk")).toBe("base.apk");
    expect(fileLabel("split_config.arm64_v8a.apk")).toBe("split_config.arm64_v8a.apk");
  });

  it("passes an unknown source id through as it is", () => {
    expect(fileLabel("shaders")).toBe("shaders");
  });

  it("matches the launch-file ids exactly", () => {
    expect(fileLabel("PlayFab")).toBe("PlayFab");
    expect(fileLabel("mod.apk")).toBe("mod.apk");
  });
});

describe("fileRows", () => {
  it("adds the launch files up into one row where the first of them appeared", () => {
    const rows = fileRows([
      { file: "base.apk", done: 50, total: 200 },
      { file: "playfab", done: 10, total: 40 },
      { file: "split.apk", done: 0, total: 30 },
      { file: "graphics", done: 5, total: 20 },
      { file: "mod", done: 0, total: 8 },
      { file: "libmaesdk", done: 2, total: 12 },
    ]);

    expect(rows).toEqual([
      { key: "base.apk", label: "base.apk", done: 50, total: 200 },
      { key: "launch-files", label: "Other files", done: 17, total: 80 },
      { key: "split.apk", label: "split.apk", done: 0, total: 30 },
    ]);
  });

  it("gives an unknown source its own row instead of dropping it or folding it in", () => {
    const rows = fileRows([
      { file: "playfab", done: 1, total: 2 },
      { file: "shaders", done: 3, total: 4 },
    ]);

    expect(rows).toEqual([
      { key: "launch-files", label: "Other files", done: 1, total: 2 },
      { key: "shaders", label: "shaders", done: 3, total: 4 },
    ]);
  });

  it("keeps a file that happens to be called Other files apart from the launch files", () => {
    const rows = fileRows([
      { file: "Other files", done: 1, total: 1 },
      { file: "mod", done: 2, total: 2 },
    ]);

    expect(rows.map(({ key }) => key)).toEqual(["Other files", "launch-files"]);
  });

  it("shows no rows before any file reports", () => {
    expect(fileRows([])).toEqual([]);
  });
});
