import { Channel, invoke } from "@tauri-apps/api/core";

const blockedStates = [
  "no_version",
  "not_installed",
  "no_recipe",
  "engine_missing",
  "files_missing",
  "files_wrong",
] as const;

/**
 * Whether a profile's game can start now. `ready` can start; `playing` means a game runs, this profile's or
 * another's, and names whose; the rest say why it cannot start: the profile has no version, the version is not
 * installed, bmac cannot start that version, the engine is not built, or a launch file is missing or wrong. It names
 * no file and no path.
 */
export type GameState =
  | { state: "ready" | (typeof blockedStates)[number] }
  | { state: "playing"; profileId: string };

/**
 * Why a game command failed: the check's states as kinds (`playing` for a launch while a game runs),
 * `unknown_profile` for an id no profile has, `unusable` for a profiles file bmac cannot read, `disk`, `forbidden`,
 * or `unknown` for anything outside that contract.
 * The backend's own text is never passed on.
 */
export type GameErrorKind = (typeof gameKinds)[number] | "unknown";

const gameKinds = [...blockedStates, "playing", "unknown_profile", "unusable", "disk", "forbidden"] as const;

/** How a game ended: the player quit, a stop ended it, the engine cannot run the version, or anything else. */
export type GameOutcome = (typeof outcomes)[number];

const outcomes = ["quit", "stopped", "incompatible", "crashed"] as const;

/**
 * What a launch reports: `started`, then `log` with the lines the game wrote since the last one, then exactly one
 * `exited`. A line can hold a local path, so the UI shows lines only behind Details.
 */
export type GameEvent =
  | { event: "started" }
  | { event: "log"; lines: string[] }
  | { event: "exited"; outcome: GameOutcome };

function toKind(error: unknown): GameErrorKind {
  return gameKinds.find((kind) => kind === error) ?? "unknown";
}

// Builds a fresh state from the known fields, so nothing else the backend sends reaches a component.
function toState(wire: unknown): GameState {
  const { state, profileId } = (wire ?? {}) as Record<string, unknown>;
  if (state === "playing" && typeof profileId === "string") return { state, profileId };
  const known = (["ready", ...blockedStates] as const).find((name) => name === state);
  if (known) return { state: known };
  throw "unknown" satisfies GameErrorKind;
}

// Builds a fresh event from the known fields, or null for a message outside the contract.
function toEvent(wire: unknown): GameEvent | null {
  const { event, lines, outcome } = (wire ?? {}) as Record<string, unknown>;
  switch (event) {
    case "started":
      return { event };
    case "log":
      if (!Array.isArray(lines) || !lines.every((line) => typeof line === "string")) return null;
      return { event, lines: [...lines] };
    case "exited": {
      const known = outcomes.find((name) => name === outcome);
      return known ? { event, outcome: known } : null;
    }
    default:
      return null;
  }
}

async function call(command: string, args?: Record<string, unknown>): Promise<unknown> {
  try {
    return await (args ? invoke<unknown>(command, args) : invoke<unknown>(command));
  } catch (error) {
    throw toKind(error);
  }
}

/** Whether the game of profile `profileId` can start now. Rejects with a {@link GameErrorKind}. */
export async function gameCheck(profileId: string): Promise<GameState> {
  return toState(await call("game_check", { profileId }));
}

/**
 * Starts the game of profile `profileId` and resolves once it has started; its events go on to `onEvent` until it
 * ends. When it cannot start, rejects with a {@link GameErrorKind}, the check's state as the kind, and sends no event.
 */
export async function gameLaunch(profileId: string, onEvent: (event: GameEvent) => void): Promise<void> {
  const channel = new Channel<unknown>();
  channel.onmessage = (wire) => {
    const event = toEvent(wire);
    if (event) onEvent(event);
  };
  await call("game_launch", { profileId, onEvent: channel });
}

/**
 * Stops the running game, whichever bmac process started it, and resolves once it is gone with whether one was
 * running. A game that ignores the stop is killed after a grace period, so this can take seconds. A game this app
 * started also ends with `exited` `stopped`. Rejects with a {@link GameErrorKind}.
 */
export async function gameStop(): Promise<boolean> {
  const stopped = await call("game_stop");
  if (typeof stopped !== "boolean") throw "unknown" satisfies GameErrorKind;
  return stopped;
}
