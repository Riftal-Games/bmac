import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  profilesCreate,
  profilesDelete,
  profilesList,
  profilesRename,
  profilesSetVersion,
} from "./profiles";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const main = { id: "p-1", name: "Main", version: "1.21.72.01" };

describe("profile IPC wrappers", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("lists the profiles with only the contract's fields", async () => {
    invoke.mockResolvedValue([
      { ...main, path: "/Users/someone/Library/Application Support/bmac" },
      { id: "p-2", name: "Fresh", version: null },
    ]);

    const profiles = await profilesList();

    expect(invoke).toHaveBeenCalledWith("profiles_list");
    expect(profiles).toEqual([main, { id: "p-2", name: "Fresh", version: null }]);
    expect(JSON.stringify(profiles)).not.toContain("someone");
  });

  it("creates a profile with the backend's argument names, a null version included", async () => {
    invoke.mockResolvedValue({ id: "p-3", name: "Survival", version: null });

    await expect(profilesCreate("Survival", null)).resolves.toEqual({ id: "p-3", name: "Survival", version: null });
    expect(invoke).toHaveBeenCalledWith("profiles_create", { name: "Survival", version: null });
  });

  it("renames, sets the version of and deletes a profile by id", async () => {
    invoke.mockResolvedValueOnce({ ...main, name: "Renamed" });
    await expect(profilesRename("p-1", "Renamed")).resolves.toEqual({ ...main, name: "Renamed" });
    expect(invoke).toHaveBeenLastCalledWith("profiles_rename", { id: "p-1", name: "Renamed" });

    invoke.mockResolvedValueOnce({ ...main, version: "1.21.80.03" });
    await expect(profilesSetVersion("p-1", "1.21.80.03")).resolves.toEqual({ ...main, version: "1.21.80.03" });
    expect(invoke).toHaveBeenLastCalledWith("profiles_set_version", { id: "p-1", version: "1.21.80.03" });

    invoke.mockResolvedValueOnce(null);
    await expect(profilesDelete("p-1")).resolves.toBeUndefined();
    expect(invoke).toHaveBeenLastCalledWith("profiles_delete", { id: "p-1" });
  });

  it.each([
    ["a list that is not an array", () => profilesList(), { profiles: [main] }],
    ["a list with one entry missing its id", () => profilesList(), [main, { name: "No id", version: null }]],
    ["a profile whose version is a number", () => profilesCreate("Main", null), { ...main, version: 12172 }],
    ["a profile without a version field", () => profilesRename("p-1", "Main"), { id: "p-1", name: "Main" }],
    ["no profile at all", () => profilesSetVersion("p-1", "1.21.72.01"), null],
  ])("rejects with unknown for %s", async (_, call, answer) => {
    invoke.mockResolvedValue(answer);
    await expect(call()).rejects.toBe("unknown");
  });

  it.each(["bad_profile_name", "unknown_profile", "last_profile", "bad_name", "disk", "unusable", "forbidden"])(
    "rejects with the backend's %s kind",
    async (kind) => {
      invoke.mockRejectedValue(kind);
      await expect(profilesDelete("p-1")).rejects.toBe(kind);
    },
  );

  it("rejects with unknown for a kind outside the profile contract, without passing its text on", async () => {
    invoke.mockRejectedValueOnce("busy");
    await expect(profilesCreate("Main", null)).rejects.toBe("unknown");

    invoke.mockRejectedValueOnce("failed to read /Users/someone/Library/Application Support/bmac/profiles.json");
    await expect(profilesList()).rejects.toBe("unknown");
  });
});
