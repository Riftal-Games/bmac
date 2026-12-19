import { beforeEach, describe, expect, it, vi } from "vitest";
import gameRs from "../../../src-tauri/src/game.rs?raw";
import ipcRs from "../../../src-tauri/src/ipc.rs?raw";
import { gameCheck, gameLaunch, gameStop, type GameEvent } from "./game";

const { invoke, channels } = vi.hoisted(() => ({
  invoke: vi.fn(),
  channels: [] as { onmessage: (message: unknown) => void }[],
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
  Channel: class {
    onmessage: (message: unknown) => void = () => {};
    constructor() {
      channels.push(this);
    }
  },
}));

const snake = (name: string) => name.replace(/(?<!^)[A-Z]/g, (letter) => `_${letter}`).toLowerCase();
const camel = (name: string) => name.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase());

// A Rust enum in the backend's source: the serde attribute right above it, and its body.
function rustEnum(source: string, name: string): { serde: string; body: string } {
  const [, serde, body] =
    source.match(new RegExp(`#\\[serde\\(([^\\]]*)\\)\\]\\npub enum ${name} \\{\\n([\\s\\S]*?)\\n\\}`)) ?? [];
  if (serde === undefined || body === undefined) throw new Error(`enum ${name} not found`);
  return { serde, body };
}

// The variants of a Rust enum in the backend's source, as serde's snake_case names them on the wire.
function variants(source: string, name: string): string[] {
  const { serde, body } = rustEnum(source, name);
  if (!serde.includes(`rename_all = "snake_case"`)) throw new Error(`enum ${name} is not snake_case`);
  return [...body.matchAll(/^ {4}([A-Z]\w*)/gm)].map(([, variant]) => snake(variant!));
}

// A Tauri command's name and its arguments as the page names them: Tauri turns snake_case arguments into camelCase.
function command(name: string): string[] {
  const params = gameRs.match(new RegExp(`#\\[tauri::command\\]\\s*pub async fn ${name}\\(([^)]*)\\)`))?.[1];
  if (params === undefined) throw new Error(`command ${name} not found`);
  return [...params.matchAll(/(\w+):\s/g)].map(([, param]) => camel(param!)).filter((param) => param !== "window");
}

const gameKinds = [
  "no_version",
  "not_installed",
  "no_recipe",
  "engine_missing",
  "files_missing",
  "files_wrong",
  "playing",
  "unknown_profile",
  "unusable",
  "disk",
  "forbidden",
];

describe("the game wrappers against the backend's source", () => {
  it("call the backend's commands with its argument names", async () => {
    expect(command("game_check")).toEqual(["profileId"]);
    expect(command("game_launch")).toEqual(["profileId", "onEvent"]);
    expect(command("game_stop")).toEqual([]);

    invoke.mockReset();
    invoke.mockResolvedValue({ state: "ready" });
    await gameCheck("p-1");
    expect(invoke).toHaveBeenLastCalledWith("game_check", { profileId: "p-1" });

    channels.length = 0;
    invoke.mockResolvedValue(null);
    await gameLaunch("p-1", () => {});
    expect(invoke).toHaveBeenLastCalledWith("game_launch", { profileId: "p-1", onEvent: channels[0] });

    invoke.mockResolvedValue(true);
    await gameStop();
    expect(invoke).toHaveBeenLastCalledWith("game_stop");
  });

  it("know every state, outcome and error kind the backend names", () => {
    expect(variants(gameRs, "GameState")).toEqual([
      "ready",
      "no_version",
      "not_installed",
      "no_recipe",
      "engine_missing",
      "files_missing",
      "files_wrong",
      "playing",
    ]);
    expect(variants(gameRs, "GameEvent")).toEqual(["started", "log", "exited"]);
    expect(variants(gameRs, "GameOutcome")).toEqual(["quit", "stopped", "incompatible", "crashed"]);
    expect(variants(ipcRs, "ErrorKind")).toEqual(expect.arrayContaining(gameKinds));
  });

  it("read the fields the backend's serde attributes put on the wire", () => {
    const state = rustEnum(gameRs, "GameState");
    expect(state.serde).toContain(`tag = "state"`);
    expect(state.body).toMatch(/#\[serde\(rename = "profileId"\)\]\s*profile_id: String,/);

    const event = rustEnum(gameRs, "GameEvent");
    expect(event.serde).toContain(`tag = "event"`);
    expect(event.body).toMatch(/^ {4}Log \{ lines: Vec<String> \},$/m);
    expect(event.body).toMatch(/^ {4}Exited \{ outcome: GameOutcome \},$/m);
  });
});

describe("gameCheck", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it.each(variants(gameRs, "GameState").filter((state) => state !== "playing"))(
    "returns %s with nothing else the backend sends",
    async (state) => {
      invoke.mockResolvedValue({ state, path: "/Users/someone/Library/Application Support/bmac" });
      await expect(gameCheck("p-1")).resolves.toStrictEqual({ state });
    },
  );

  it("returns playing with the running game's profile id", async () => {
    invoke.mockResolvedValue({ state: "playing", profileId: "p-2", pid: 4242 });
    await expect(gameCheck("p-1")).resolves.toStrictEqual({ state: "playing", profileId: "p-2" });
  });

  it.each([
    ["a state outside the contract", { state: "launching" }],
    ["playing without a profile id", { state: "playing" }],
    ["playing with a numeric profile id", { state: "playing", profileId: 2 }],
    ["a bare string", "ready"],
    ["no answer at all", null],
  ])("rejects with unknown for %s", async (_, answer) => {
    invoke.mockResolvedValue(answer);
    await expect(gameCheck("p-1")).rejects.toBe("unknown");
  });

  it.each(gameKinds)("rejects with the backend's %s kind", async (kind) => {
    invoke.mockRejectedValue(kind);
    await expect(gameCheck("p-1")).rejects.toBe(kind);
  });

  it("rejects with unknown for a kind outside the game contract, without passing its text on", async () => {
    invoke.mockRejectedValueOnce("busy");
    await expect(gameCheck("p-1")).rejects.toBe("unknown");

    invoke.mockRejectedValueOnce("No such file: /Users/someone/Library/Application Support/bmac/versions/1.26.71.1");
    await expect(gameCheck("p-1")).rejects.toBe("unknown");
  });
});

describe("gameLaunch", () => {
  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  it("hands on started, log and exited events built from their known fields", async () => {
    const events: GameEvent[] = [];
    invoke.mockResolvedValue(null);

    await gameLaunch("p-1", (event) => events.push(event));
    const [channel] = channels;
    channel!.onmessage({ event: "started", pid: 4242 });
    channel!.onmessage({ event: "log", lines: ["Loading /Users/someone/game", "World ready"], file: "/tmp/x" });
    channel!.onmessage({ event: "exited", outcome: "stopped", code: 0 });

    expect(events).toStrictEqual([
      { event: "started" },
      { event: "log", lines: ["Loading /Users/someone/game", "World ready"] },
      { event: "exited", outcome: "stopped" },
    ]);
  });

  it.each(variants(gameRs, "GameOutcome"))("hands on an exit with the %s outcome", async (outcome) => {
    const events: GameEvent[] = [];
    invoke.mockResolvedValue(null);

    await gameLaunch("p-1", (event) => events.push(event));
    channels[0]!.onmessage({ event: "exited", outcome });

    expect(events).toStrictEqual([{ event: "exited", outcome }]);
  });

  it("drops malformed messages and passes none of them on", async () => {
    const events: GameEvent[] = [];
    invoke.mockResolvedValue(null);

    await gameLaunch("p-1", (event) => events.push(event));
    for (const message of [
      null,
      "started",
      { event: "teleported" },
      { event: "log" },
      { event: "log", lines: "World ready" },
      { event: "log", lines: ["World ready", 7] },
      { event: "exited" },
      { event: "exited", outcome: "exploded" },
      { event: "exited", outcome: 51 },
    ]) {
      channels[0]!.onmessage(message);
    }
    channels[0]!.onmessage({ event: "log", lines: [] });

    expect(events).toStrictEqual([{ event: "log", lines: [] }]);
  });

  it("hands on a copy of the lines, not the backend's array", async () => {
    const events: GameEvent[] = [];
    invoke.mockResolvedValue(null);
    const lines = ["World ready"];

    await gameLaunch("p-1", (event) => events.push(event));
    channels[0]!.onmessage({ event: "log", lines });
    lines.push("later");

    expect(events).toStrictEqual([{ event: "log", lines: ["World ready"] }]);
  });

  it.each(gameKinds)("rejects a refused launch with the backend's %s kind", async (kind) => {
    invoke.mockRejectedValue(kind);
    await expect(gameLaunch("p-1", () => {})).rejects.toBe(kind);
  });

  it("rejects with unknown for an error outside the contract, without passing its text on", async () => {
    invoke.mockRejectedValue("failed to start /Users/someone/.cache/bmac-core/mcpelauncher-client");
    await expect(gameLaunch("p-1", () => {})).rejects.toBe("unknown");
  });
});

describe("gameStop", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("returns whether a game was running", async () => {
    invoke.mockResolvedValueOnce(true);
    await expect(gameStop()).resolves.toBe(true);

    invoke.mockResolvedValueOnce(false);
    await expect(gameStop()).resolves.toBe(false);
  });

  it("rejects with unknown for an answer that is not a boolean", async () => {
    invoke.mockResolvedValue("yes");
    await expect(gameStop()).rejects.toBe("unknown");
  });

  it("rejects with the backend's disk kind, and unknown for anything else without passing its text on", async () => {
    invoke.mockRejectedValueOnce("disk");
    await expect(gameStop()).rejects.toBe("disk");

    invoke.mockRejectedValueOnce("internal");
    await expect(gameStop()).rejects.toBe("unknown");

    invoke.mockRejectedValueOnce("kill failed for pid 4242");
    await expect(gameStop()).rejects.toBe("unknown");
  });
});
