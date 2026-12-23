import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  profilesCreate,
  profilesDeleteWithData,
  profilesDuplicate,
  profilesList,
  profilesRename,
  profilesSetVersion,
  profilesSetWindow,
} from "./profiles";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const main = { id: "p-1", name: "Main", version: "1.21.72.01", window: null };

describe("profile IPC wrappers", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("lists the profiles with only the contract's fields", async () => {
    invoke.mockResolvedValue([
      { ...main, path: "/Users/someone/Library/Application Support/bmac" },
      {
        id: "p-2",
        name: "Fresh",
        version: null,
        window: { width: 1600, height: 900, path: "/Users/someone" },
      },
    ]);

    const profiles = await profilesList();

    expect(invoke).toHaveBeenCalledWith("profiles_list");
    expect(profiles).toEqual([main, { id: "p-2", name: "Fresh", version: null, window: { width: 1600, height: 900 } }]);
    expect(JSON.stringify(profiles)).not.toContain("someone");
  });

  it("creates a profile with the backend's argument names, a null version included", async () => {
    const made = { id: "p-3", name: "Survival", version: null, window: null };
    invoke.mockResolvedValue(made);

    await expect(profilesCreate("Survival", null)).resolves.toEqual(made);
    expect(invoke).toHaveBeenCalledWith("profiles_create", { name: "Survival", version: null });
  });

  it("renames, sets the version of and deletes a profile by id, asking for its data to go too", async () => {
    invoke.mockResolvedValueOnce({ ...main, name: "Renamed" });
    await expect(profilesRename("p-1", "Renamed")).resolves.toEqual({ ...main, name: "Renamed" });
    expect(invoke).toHaveBeenLastCalledWith("profiles_rename", { id: "p-1", name: "Renamed" });

    invoke.mockResolvedValueOnce({ ...main, version: "1.21.80.03" });
    await expect(profilesSetVersion("p-1", "1.21.80.03")).resolves.toEqual({ ...main, version: "1.21.80.03" });
    expect(invoke).toHaveBeenLastCalledWith("profiles_set_version", { id: "p-1", version: "1.21.80.03" });

    invoke.mockResolvedValueOnce(null);
    await expect(profilesDeleteWithData("p-1")).resolves.toBeUndefined();
    expect(invoke.mock.lastCall).toStrictEqual(["profiles_delete", { id: "p-1", withData: true }]);
  });

  it("duplicates a profile by id, returning only the contract's fields", async () => {
    invoke.mockResolvedValue({ ...main, id: "p-4", name: "Main copy", path: "/Users/someone" });

    await expect(profilesDuplicate("p-1")).resolves.toStrictEqual({ ...main, id: "p-4", name: "Main copy" });
    expect(invoke).toHaveBeenCalledWith("profiles_duplicate", { id: "p-1" });
  });

  it("rejects a duplicate with the backend's kind, or unknown for an answer that is no profile", async () => {
    invoke.mockRejectedValueOnce("uncopyable");
    await expect(profilesDuplicate("p-1")).rejects.toBe("uncopyable");

    invoke.mockResolvedValueOnce(null);
    await expect(profilesDuplicate("p-1")).rejects.toBe("unknown");
  });

  it("saves a window size, sending null as itself so the default is stored", async () => {
    const size = { width: 1920, height: 1080 };
    invoke.mockResolvedValueOnce({ ...main, window: size });
    await expect(profilesSetWindow("p-1", size)).resolves.toEqual({ ...main, window: size });
    expect(invoke).toHaveBeenLastCalledWith("profiles_set_window", { id: "p-1", window: size });

    invoke.mockResolvedValueOnce(main);
    await expect(profilesSetWindow("p-1", null)).resolves.toEqual(main);
    expect(invoke.mock.lastCall?.[1]).toStrictEqual({ id: "p-1", window: null });
  });

  it.each([
    ["a window missing a side", () => profilesSetWindow("p-1", null), { ...main, window: { width: 1600 } }],
    ["a window that is a string", () => profilesSetWindow("p-1", null), { ...main, window: "1600x900" }],
    ["a list that is not an array", () => profilesList(), { profiles: [main] }],
    ["a list with one entry missing its id", () => profilesList(), [main, { name: "No id", version: null }]],
    ["a profile whose version is a number", () => profilesCreate("Main", null), { ...main, version: 12172 }],
    ["a profile without a version field", () => profilesRename("p-1", "Main"), { id: "p-1", name: "Main" }],
    ["no profile at all", () => profilesSetVersion("p-1", "1.21.72.01"), null],
  ])("rejects with unknown for %s", async (_, call, answer) => {
    invoke.mockResolvedValue(answer);
    await expect(call()).rejects.toBe("unknown");
  });

  const kinds = ["bad_profile_name", "unknown_profile", "last_profile", "bad_name", "bad_window_size"];

  const copyKinds = ["playing", "folder_unwritable", "no_space", "changed", "uncopyable"];

  it.each([...kinds, ...copyKinds, "disk", "unusable", "forbidden"])(
    "rejects with the backend's %s kind",
    async (kind) => {
      invoke.mockRejectedValue(kind);
      await expect(profilesDeleteWithData("p-1")).rejects.toBe(kind);
    },
  );

  it("rejects with unknown for a kind outside the profile contract, without passing its text on", async () => {
    invoke.mockRejectedValueOnce("busy");
    await expect(profilesCreate("Main", null)).rejects.toBe("unknown");

    invoke.mockRejectedValueOnce("failed to read /Users/someone/Library/Application Support/bmac/profiles.json");
    await expect(profilesList()).rejects.toBe("unknown");
  });
});
