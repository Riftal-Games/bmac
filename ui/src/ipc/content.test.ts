import { beforeEach, describe, expect, it, vi } from "vitest";
import contentRs from "../../../src-tauri/src/content.rs?raw";
import ipcRs from "../../../src-tauri/src/ipc.rs?raw";
import libRs from "../../../src-tauri/src/lib.rs?raw";
import { contentWorlds } from "./content";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const snake = (name: string) => name.replace(/(?<!^)[A-Z]/g, (letter) => `_${letter}`).toLowerCase();
const camel = (name: string) => name.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase());

// The variants of the backend's ErrorKind, as serde's snake_case names them on the wire.
function errorKinds(): string[] {
  const body = ipcRs.match(/#\[serde\(rename_all = "snake_case"\)\]\npub enum ErrorKind \{\n([\s\S]*?)\n\}/)?.[1];
  if (body === undefined) throw new Error("enum ErrorKind not found");
  return [...body.matchAll(/^ {4}([A-Z]\w*)/gm)].map(([, variant]) => snake(variant!));
}

// A Tauri command's arguments as the page names them: Tauri turns snake_case arguments into camelCase.
function command(name: string): string[] {
  const params = contentRs.match(new RegExp(`#\\[tauri::command\\]\\s*pub async fn ${name}\\(([^)]*)\\)`))?.[1];
  if (params === undefined) throw new Error(`command ${name} not found`);
  return [...params.matchAll(/(\w+):\s/g)].map(([, param]) => camel(param!)).filter((param) => param !== "window");
}

// The fields of the backend's World as they go on the wire.
function worldFields(): string[] {
  const match = contentRs.match(/#\[serde\(rename_all = "camelCase"\)\]\npub struct World \{\n([\s\S]*?)\n\}/);
  if (match?.[1] === undefined) throw new Error("struct World not found");
  return [...match[1].matchAll(/^ {4}(\w+):/gm)].map(([, field]) => camel(field!));
}

const contentKinds = ["unknown_profile", "disk", "unusable", "forbidden"];

const home = { id: "w-1", name: "Home base", lastPlayed: 1_766_300_000, hasIcon: true };
const fresh = { id: "w-2", name: "Fresh", lastPlayed: null, hasIcon: false };

describe("contentWorlds against the backend's source", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("calls the registered command with its argument name", async () => {
    expect(libRs).toMatch(/^\s*content::content_worlds,$/m);
    expect(command("content_worlds")).toEqual(["profileId"]);

    invoke.mockResolvedValue([]);
    await contentWorlds("p-1");
    expect(invoke).toHaveBeenCalledWith("content_worlds", { profileId: "p-1" });
  });

  it("reads the fields the backend puts on the wire, and knows its error kinds", () => {
    expect(worldFields()).toEqual(Object.keys(home));
    expect(errorKinds()).toEqual(expect.arrayContaining(contentKinds));
  });
});

describe("contentWorlds", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("returns the worlds in the backend's order, with only the contract's fields", async () => {
    invoke.mockResolvedValue([
      { ...home, path: "/Users/someone/Library/Application Support/bmac/worlds/w-1" },
      fresh,
    ]);

    const worlds = await contentWorlds("p-1");

    expect(worlds).toEqual([home, fresh]);
    expect(JSON.stringify(worlds)).not.toContain("someone");
  });

  it.each([
    ["a list that is not an array", { worlds: [home] }],
    ["no list at all", null],
    ["a world without an id", [{ ...home, id: undefined }]],
    ["a world whose name is a number", [{ ...home, name: 7 }]],
    ["a world whose last played time is text", [{ ...home, lastPlayed: "today" }]],
    ["a world whose last played time is not a number of seconds", [{ ...home, lastPlayed: Number.NaN }]],
    ["a world without hasIcon", [{ id: "w-1", name: "Home base", lastPlayed: null }]],
    ["a list holding null", [home, null]],
  ])("rejects with unknown for %s", async (_, answer) => {
    invoke.mockResolvedValue(answer);
    await expect(contentWorlds("p-1")).rejects.toBe("unknown");
  });

  it.each(contentKinds)("rejects with the backend's %s kind", async (kind) => {
    invoke.mockRejectedValue(kind);
    await expect(contentWorlds("p-1")).rejects.toBe(kind);
  });

  it("rejects with unknown for a kind outside the content contract, without passing its text on", async () => {
    invoke.mockRejectedValueOnce("internal");
    await expect(contentWorlds("p-1")).rejects.toBe("unknown");

    invoke.mockRejectedValueOnce("failed to read /Users/someone/Library/Application Support/bmac/worlds");
    await expect(contentWorlds("p-1")).rejects.toBe("unknown");
  });
});
