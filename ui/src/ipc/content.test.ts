import { beforeEach, describe, expect, it, vi } from "vitest";
import coreContentRs from "../../../crates/launcher-core/src/content/mod.rs?raw";
import contentRs from "../../../src-tauri/src/content.rs?raw";
import ipcRs from "../../../src-tauri/src/ipc.rs?raw";
import libRs from "../../../src-tauri/src/lib.rs?raw";
import {
  contentDelete,
  contentIcon,
  contentImport,
  contentImportDropped,
  contentPacks,
  contentWorlds,
  onContentDrag,
  type ContentItemKind,
} from "./content";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
const onDragDropEvent = vi.fn();
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({ onDragDropEvent: (...args: unknown[]) => onDragDropEvent(...args) }),
}));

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
  // Tauri fills in the window and the app's state itself.
  const fromPage = params.replace(/\w+:\s*State<[^>]*>/g, "");
  return [...fromPage.matchAll(/(\w+):\s/g)].map(([, param]) => camel(param!)).filter((param) => param !== "window");
}

// The fields of one of the backend's structs as they go on the wire.
function structFields(name: string): string[] {
  const pattern = new RegExp(`#\\[serde\\(rename_all = "camelCase"\\)\\]\\npub struct ${name} \\{\\n([\\s\\S]*?)\\n\\}`);
  const body = contentRs.match(pattern)?.[1];
  if (body === undefined) throw new Error(`struct ${name} not found`);
  return [...body.matchAll(/^ {4}(\w+):/gm)].map(([, field]) => camel(field!));
}

// The variants of the backend's PackKind, as serde's snake_case names them on the wire.
function packKinds(): string[] {
  const body = coreContentRs.match(/#\[serde\(rename_all = "snake_case"\)\]\npub enum PackKind \{\n([\s\S]*?)\n\}/)?.[1];
  if (body === undefined) throw new Error("enum PackKind not found");
  return [...body.matchAll(/^ {4}([A-Z]\w*)/gm)].map(([, variant]) => snake(variant!));
}

// The kinds content_icon takes, from the match in ItemKind::parse.
function itemKinds(): string[] {
  const body = coreContentRs.match(/pub fn parse\(text: &str\) -> Option<Self> \{\n([\s\S]*?)\n {4}\}/)?.[1];
  if (body === undefined) throw new Error("ItemKind::parse not found");
  return [...body.matchAll(/"(\w+)" => Some/g)].map(([, kind]) => kind!);
}

// The fields of a struct that goes on the wire under its own field names, with no serde attribute to rename them.
function plainStructFields(name: string): string[] {
  const pattern = new RegExp(`#\\[derive\\([^\\]]*Serialize[^\\]]*\\)\\]\\npub struct ${name} \\{\\n([\\s\\S]*?)\\n\\}`);
  const body = contentRs.match(pattern)?.[1];
  if (body === undefined) throw new Error(`struct ${name} not found`);
  return [...body.matchAll(/^ {4}(\w+):/gm)].map(([, field]) => field!);
}

const kinds: ContentItemKind[] = ["world", "resource_pack", "behavior_pack"];
const contentKinds = [
  "unknown_profile",
  "unknown_item",
  "disk",
  "unusable",
  "forbidden",
];
// Why one file of an import can fail, beyond the kinds the listing commands share.
const importKinds = ["not_content", "unsupported_content", "too_large", "no_space", "playing"];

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
    expect(structFields("World")).toEqual(Object.keys(home));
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

const textures = { kind: "resource_pack", id: "faithful", name: "Faithful", version: "1.2.0", hasIcon: true };
const rules = { kind: "behavior_pack", id: "backpacks", name: "Backpacks", version: null, hasIcon: false };

describe("contentPacks", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("calls the registered command with its argument name, and reads the backend's fields and kinds", async () => {
    expect(libRs).toMatch(/^\s*content::content_packs,$/m);
    expect(command("content_packs")).toEqual(["profileId"]);
    expect(structFields("Pack")).toEqual(Object.keys(textures));
    expect(packKinds()).toEqual([textures.kind, rules.kind]);

    invoke.mockResolvedValue([]);
    await contentPacks("p-1");
    expect(invoke).toHaveBeenCalledWith("content_packs", { profileId: "p-1" });
  });

  it("returns the packs in the backend's order, built afresh with only the contract's fields", async () => {
    const wire = { ...textures, path: "/Users/someone/packs/faithful" };
    invoke.mockResolvedValue([wire, rules]);

    const packs = await contentPacks("p-1");

    expect(packs).toEqual([textures, rules]);
    expect(packs[0]).not.toBe(wire);
  });

  it.each([
    ["a list that is not an array", { packs: [rules] }],
    ["no list at all", null],
    ["a list holding null", [rules, null]],
    ["a pack of another kind", [{ ...rules, kind: "world" }]],
    ["a pack without a kind", [{ ...rules, kind: undefined }]],
    ["a pack without an id", [{ ...rules, id: undefined }]],
    ["a pack whose name is a number", [{ ...rules, name: 7 }]],
    ["a pack whose version is a number", [{ ...rules, version: 1 }]],
    ["a pack without a version", [{ ...rules, version: undefined }]],
    ["a pack without hasIcon", [{ ...rules, hasIcon: undefined }]],
  ])("rejects with unknown for %s", async (_, answer) => {
    invoke.mockResolvedValue(answer);
    await expect(contentPacks("p-1")).rejects.toBe("unknown");
  });

  it("rejects with the backend's kind, and with unknown for its free text", async () => {
    invoke.mockRejectedValueOnce("unknown_profile");
    await expect(contentPacks("p-1")).rejects.toBe("unknown_profile");

    invoke.mockRejectedValueOnce("failed to read /Users/someone/packs");
    await expect(contentPacks("p-1")).rejects.toBe("unknown");
  });
});

describe("contentIcon", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("calls the registered command with its argument names, for each kind the backend knows", async () => {
    expect(libRs).toMatch(/^\s*content::content_icon,$/m);
    expect(command("content_icon")).toEqual(["profileId", "kind", "id"]);
    expect(itemKinds()).toEqual(kinds);

    invoke.mockResolvedValue(null);
    for (const kind of kinds) {
      await contentIcon("p-1", kind, "w-1");
      expect(invoke).toHaveBeenLastCalledWith("content_icon", { profileId: "p-1", kind, id: "w-1" });
    }
  });

  it.each(["data:image/jpeg;base64,/9j/4AAQ", "data:image/png;base64,iVBORw0KGgo=", null])(
    "returns %s as it came",
    async (answer) => {
      invoke.mockResolvedValue(answer);
      await expect(contentIcon("p-1", "world", "w-1")).resolves.toBe(answer);
    },
  );

  it.each([
    ["another image type", "data:image/svg+xml;base64,PHN2Zz4="],
    ["a page", "data:text/html;base64,PGI+"],
    ["an image that is not base64", "data:image/png,iVBORw0KGgo="],
    ["a web address", "https://example.com/data:image/png;base64,iVBORw0KGgo="],
    ["a second line that looks right", "x\ndata:image/png;base64,iVBORw0KGgo="],
    ["a path", "/Users/someone/world_icon.jpeg"],
    ["empty text", ""],
    ["nothing", undefined],
    ["a list holding a good one", ["data:image/png;base64,iVBORw0KGgo="]],
  ])("rejects with unknown for %s", async (_, answer) => {
    invoke.mockResolvedValue(answer);
    await expect(contentIcon("p-1", "world", "w-1")).rejects.toBe("unknown");
  });

  it.each(contentKinds)("rejects with the backend's %s kind", async (kind) => {
    invoke.mockRejectedValue(kind);
    await expect(contentIcon("p-1", "world", "w-1")).rejects.toBe(kind);
  });

  it("rejects with unknown for a kind outside the content contract, without passing its text on", async () => {
    invoke.mockRejectedValue("failed to read /Users/someone/world_icon.jpeg");
    await expect(contentIcon("p-1", "world", "w-1")).rejects.toBe("unknown");
  });
});

const added = [
  { kind: "behavior_pack", id: "backpacks", name: "Backpacks" },
  { kind: "resource_pack", id: "faithful", name: "Faithful" },
  { kind: "world", id: "w-1", name: "Home base" },
];

describe("contentImport against the backend's source", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("calls the registered command with its argument name", async () => {
    expect(libRs).toMatch(/^\s*content::content_import,$/m);
    expect(command("content_import")).toEqual(["profileId"]);
    expect(contentRs).toMatch(/fn content_import\([^)]*\) -> Result<Option<Import>, ErrorKind>/);

    invoke.mockResolvedValue(null);
    await contentImport("p-1");
    expect(invoke).toHaveBeenCalledWith("content_import", { profileId: "p-1" });
  });

  it("reads the fields the backend puts on the wire, and knows its item and error kinds", () => {
    expect(plainStructFields("Import")).toEqual(["added", "failures"]);
    expect(plainStructFields("Added")).toEqual(Object.keys(added[0]!));
    expect(itemKinds().sort()).toEqual(added.map(({ kind }) => kind).sort());
    expect(errorKinds()).toEqual(expect.arrayContaining([...contentKinds, ...importKinds]));
  });
});

describe("contentImport", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("calls content_import with the profile, and returns null for a cancel", async () => {
    invoke.mockResolvedValue(null);

    await expect(contentImport("p-1")).resolves.toBeNull();

    expect(invoke.mock.calls).toEqual([["content_import", { profileId: "p-1" }]]);
  });

  it("builds the result afresh with only the contract's fields, hiding failures it doesn't know", async () => {
    const wire = {
      added: added.map((item) => ({ ...item, path: "/Users/someone/x.mcpack" })),
      failures: ["not_content", "internal", "failed to read /Users/someone/x.mcworld", "too_large"],
      files: ["/Users/someone/x.mcpack"],
    };
    invoke.mockResolvedValue(wire);

    await expect(contentImport("p-1")).resolves.toStrictEqual({
      added,
      failures: ["not_content", "unknown", "unknown", "too_large"],
    });
  });

  it.each([
    ["nothing", undefined],
    ["no added list", { failures: [] }],
    ["no failures list", { added: [] }],
    ["an item of another kind", { added: [{ ...added[0], kind: "skin_pack" }], failures: [] }],
    ["an item without an id", { added: [{ ...added[0], id: undefined }], failures: [] }],
    ["an item whose name is a number", { added: [{ ...added[0], name: 7 }], failures: [] }],
  ])("rejects with unknown for %s", async (_, answer) => {
    invoke.mockResolvedValue(answer);
    await expect(contentImport("p-1")).rejects.toBe("unknown");
  });

  it.each([...contentKinds, ...importKinds])("rejects with the backend's %s kind", async (kind) => {
    invoke.mockRejectedValue(kind);
    await expect(contentImport("p-1")).rejects.toBe(kind);
  });
});

describe("contentDelete", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("calls the registered command with the backend's argument names, for each kind it knows", async () => {
    expect(libRs).toMatch(/^\s*content::content_delete,$/m);
    expect(command("content_delete")).toEqual(["profileId", "kind", "id"]);
    expect(contentRs).toMatch(/fn content_delete\([^)]*\) -> Result<\(\), ErrorKind>/);
    expect(itemKinds()).toEqual(kinds);
    expect(errorKinds()).toEqual(expect.arrayContaining(["unknown_item", "playing", "folder_unwritable", "no_space"]));

    invoke.mockResolvedValue(null);
    for (const kind of kinds) {
      await expect(contentDelete("p-1", kind, "w-1")).resolves.toBeUndefined();
      expect(invoke).toHaveBeenLastCalledWith("content_delete", { profileId: "p-1", kind, id: "w-1" });
    }
  });

  it.each([...contentKinds, ...importKinds])("rejects with the backend's %s kind", async (kind) => {
    invoke.mockRejectedValue(kind);
    await expect(contentDelete("p-1", "world", "w-1")).rejects.toBe(kind);
  });

  it.each(["folder_unwritable", "failed to remove /Users/someone/worlds/w-1"])(
    "rejects with unknown for %s",
    async (error) => {
      invoke.mockRejectedValue(error);
      await expect(contentDelete("p-1", "world", "w-1")).rejects.toBe("unknown");
    },
  );
});

describe("contentImportDropped", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("calls the registered command with its argument name, matching the backend's result", async () => {
    expect(libRs).toMatch(/^\s*content::content_import_dropped,$/m);
    expect(command("content_import_dropped")).toEqual(["profileId"]);
    expect(contentRs).toMatch(/fn content_import_dropped\([^)]*\) -> Result<Option<Import>, ErrorKind>/);

    invoke.mockResolvedValue(null);
    await expect(contentImportDropped("p-1")).resolves.toBeNull();
    expect(invoke.mock.calls).toEqual([["content_import_dropped", { profileId: "p-1" }]]);
  });

  it("builds the result afresh, as contentImport does", async () => {
    invoke.mockResolvedValue({
      added: added.map((item) => ({ ...item, path: "/Users/someone/x.mcpack" })),
      failures: ["not_content", "failed to read /Users/someone/x.mcworld"],
    });

    await expect(contentImportDropped("p-1")).resolves.toStrictEqual({
      added,
      failures: ["not_content", "unknown"],
    });
  });

  it.each([...contentKinds, ...importKinds])("rejects with the backend's %s kind", async (kind) => {
    invoke.mockRejectedValue(kind);
    await expect(contentImportDropped("p-1")).rejects.toBe(kind);
  });

  it("rejects with unknown for an answer outside the contract or free text", async () => {
    invoke.mockResolvedValueOnce({ added: [] });
    await expect(contentImportDropped("p-1")).rejects.toBe("unknown");

    invoke.mockRejectedValueOnce("failed to read /Users/someone/x.mcworld");
    await expect(contentImportDropped("p-1")).rejects.toBe("unknown");
  });
});

describe("onContentDrag", () => {
  const paths = ["/Users/someone/Downloads/Secret world.mcworld"];
  const position = { x: 40, y: 50 };
  const unlisten = vi.fn();
  const listen = async () => {
    const handler = vi.fn();
    const stop = await onContentDrag(handler);
    const [emit] = onDragDropEvent.mock.lastCall as [(event: unknown) => void];
    const send = (payload: object) => emit({ event: "tauri://drag", id: 1, payload });
    return { handler, stop, send };
  };

  beforeEach(() => {
    onDragDropEvent.mockReset().mockResolvedValue(unlisten);
    unlisten.mockReset();
  });

  it("passes only enter, drop and leave, never a path or a position", async () => {
    const { handler, send } = await listen();

    send({ type: "enter", paths, position });
    send({ type: "over", position });
    send({ type: "drop", paths, position });
    send({ type: "enter", paths, position });
    send({ type: "leave" });

    expect(handler.mock.calls).toStrictEqual([["enter"], ["drop"], ["enter"], ["leave"]]);
  });

  it("reports no drag without a file, and a drop without one as a leave", async () => {
    const { handler, send } = await listen();

    send({ type: "enter", paths: [], position });
    expect(handler).not.toHaveBeenCalled();
    send({ type: "drop", paths: [], position });

    expect(handler.mock.calls).toStrictEqual([["leave"]]);
  });

  it("stops listening, and reports nothing after", async () => {
    const { handler, stop, send } = await listen();

    stop();
    send({ type: "drop", paths, position });

    expect(unlisten).toHaveBeenCalledOnce();
    expect(handler).not.toHaveBeenCalled();
  });

  it("swallows a failing unlisten", async () => {
    // Not a mock function: that would handle the rejected promise itself.
    onDragDropEvent.mockResolvedValue(() => Promise.reject(new Error("gone")));
    const { stop } = await listen();

    expect(() => stop()).not.toThrow();
    // Long enough for an unhandled rejection to be reported, which fails the run.
    await new Promise((resolve) => setTimeout(resolve, 0));
  });

  it("rejects with unknown without the error's text, and ignores a listener left registered", async () => {
    onDragDropEvent.mockRejectedValue(new Error("failed for /Users/someone/x.mcworld"));
    const handler = vi.fn();

    await expect(onContentDrag(handler)).rejects.toBe("unknown");

    const [emit] = onDragDropEvent.mock.lastCall as [(event: unknown) => void];
    emit({ payload: { type: "enter", paths, position } });
    expect(handler).not.toHaveBeenCalled();
  });
});
