import { describe, expect, it } from "vitest";
import { versionLine } from "./profileText";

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
});
