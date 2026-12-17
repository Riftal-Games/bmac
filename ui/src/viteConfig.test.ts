import { describe, expect, it } from "vitest";
import { developerBuild } from "../vite.config";

describe("developerBuild", () => {
  it("is off in a release build with no developer flag", () => {
    expect(developerBuild("production", { TAURI_ENV_DEBUG: "false" })).toBe(false);
    expect(developerBuild("production", {})).toBe(false);
  });

  it("is on when the Vite dev server or Vitest serves the UI", () => {
    expect(developerBuild("development", {})).toBe(true);
    expect(developerBuild("test", {})).toBe(true);
  });

  it("is on in a Tauri debug build", () => {
    expect(developerBuild("production", { TAURI_ENV_DEBUG: "true" })).toBe(true);
  });

  it("is on in a release build made with VITE_BMAC_DEV=1", () => {
    expect(developerBuild("production", { VITE_BMAC_DEV: "1" })).toBe(true);
  });

  it("ignores developer flags set to anything but their on value", () => {
    expect(developerBuild("production", { VITE_BMAC_DEV: "0", TAURI_ENV_DEBUG: "" })).toBe(false);
    expect(developerBuild("production", { VITE_BMAC_DEV: "true" })).toBe(false);
  });

  it("is what this test run was built with", () => {
    expect(__BMAC_DEV__).toBe(true);
  });
});
