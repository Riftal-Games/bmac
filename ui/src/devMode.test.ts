import { describe, expect, it } from "vitest";
import { isDevMode } from "./devMode";

describe("isDevMode", () => {
  it("is off in a release build with no developer flag", () => {
    expect(isDevMode({ DEV: false, TAURI_ENV_DEBUG: "false" })).toBe(false);
    expect(isDevMode({ DEV: false })).toBe(false);
  });

  it("is on when the Vite dev server serves the UI", () => {
    expect(isDevMode({ DEV: true })).toBe(true);
  });

  it("is on in a Tauri debug build", () => {
    expect(isDevMode({ DEV: false, TAURI_ENV_DEBUG: "true" })).toBe(true);
  });

  it("is on in a release build made with VITE_BMAC_DEV=1", () => {
    expect(isDevMode({ DEV: false, VITE_BMAC_DEV: "1" })).toBe(true);
  });

  it("ignores developer flags set to anything but their on value", () => {
    expect(isDevMode({ DEV: false, VITE_BMAC_DEV: "0", TAURI_ENV_DEBUG: "" })).toBe(false);
    expect(isDevMode({ DEV: false, VITE_BMAC_DEV: "true" })).toBe(false);
  });
});
