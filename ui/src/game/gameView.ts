import type { GameErrorKind, GameState } from "../ipc/game";
import { ALREADY_RUNNING, playOffReason } from "../library/profileText";

/**
 * The one game the launcher knows of. `attached` is whether this app started it and so hears its events; a game
 * found by a check (started by an earlier run or the CLI) is not, and is watched by checking again.
 */
export type GameSession =
  | { status: "idle" }
  | { status: "starting"; profileId: string }
  | { status: "playing"; profileId: string; attached: boolean }
  | { status: "stopping"; profileId: string; attached: boolean };

/** The last game check, the profile it is for, and the check key it answered for. */
export type GameCheck =
  | { status: "loading"; profileId: string | null }
  | { status: "ready"; profileId: string; key: string; state: GameState }
  | { status: "error"; profileId: string; kind: GameErrorKind };

/** What the game means for one profile's main action, once T-040's rules have offered Play. */
export type GameView =
  | { status: "checking" }
  | { status: "ready" }
  | { status: "blocked"; reason: string }
  /** A launch file is missing or wrong; downloading the version brings it. */
  | { status: "missing_files" }
  | { status: "starting" }
  | { status: "playing" }
  | { status: "stopping" };

/** The profile whose game runs, while it runs or stops. */
export function playingProfile(session: GameSession): string | null {
  return session.status === "playing" || session.status === "stopping" ? session.profileId : null;
}

/** `key` is the check key now; a launch files' answer for an earlier one is waited out, see below. */
export function gameView(profileId: string, session: GameSession, check: GameCheck, key: string): GameView {
  if (session.status !== "idle") {
    if (session.profileId !== profileId) return { status: "blocked", reason: ALREADY_RUNNING };
    return { status: session.status };
  }
  if (check.profileId !== profileId || check.status === "loading") return { status: "checking" };
  // A failed check decides nothing: the launch runs the same check and says why it refuses.
  if (check.status === "error") return { status: "ready" };
  const { state } = check;
  if (state.state === "ready") return { status: "ready" };
  // This profile's game with no session is an answer the session has since moved past; the next check settles it.
  if (state.state === "playing" && state.profileId === profileId) return { status: "checking" };
  if (state.state === "files_missing" || state.state === "files_wrong") {
    // A finished download changes the key, and the files it brought make the old answer wrong until the next one.
    return check.key === key ? { status: "missing_files" } : { status: "checking" };
  }
  return { status: "blocked", reason: playOffReason(state.state) };
}
