import type { GameView } from "../game/gameView";
import type { GoogleAccountState } from "../google/useGoogleAccount";
import { downloadBlock, type Terms } from "../versions/downloadBlock";
import type { DownloadState } from "../versions/useDownload";
import { CHOOSE_VERSION, downloadFailureLines } from "./profileText";
import { WAIT_FOR_IMPORT } from "./versionText";

export const SIGN_IN_LINE = "Use the Google account that owns the game.";

/**
 * Why the header's Download is off or what went wrong, in one line. `beside` lines sit next to the picker as in A5;
 * the others go under the header with their step, if any.
 */
export type Reason = {
  text: string;
  tone: "muted" | "warning" | "danger";
  beside: boolean;
  action: "review" | "retry" | null;
  alert: boolean;
};

export type MainAction =
  | { kind: "checking" }
  | { kind: "sign_in"; waiting: boolean }
  /**
   * `off` is greyed with its reason in a tooltip; `checking` is greyed and busy until the game check first answers;
   * `starting` is busy until the game has started.
   */
  | { kind: "play"; state: "on" | "off" | "checking" | "starting"; reason: string | null }
  | { kind: "stop"; stopping: boolean }
  /** `running` while this version downloads, when the download card stands in its place; `retry` after a failure. */
  | { kind: "download"; off: boolean; busy: boolean; running: boolean; retry: boolean; reason: Reason | null };

const downloadAction = (
  off: boolean,
  {
    busy = false,
    running = false,
    retry = false,
    reason = null,
  }: { busy?: boolean; running?: boolean; retry?: boolean; reason?: Reason | null } = {},
): MainAction => ({ kind: "download", off, busy, running, retry, reason });

const line = (text: string, tone: Reason["tone"], extra: Partial<Reason> = {}): Reason => ({
  text,
  tone,
  beside: false,
  action: null,
  alert: false,
  ...extra,
});

/** Play as the game check and session allow it, once T-040's rules have offered Play. */
function play(game: Exclude<GameView, { status: "missing_files" }>): MainAction {
  switch (game.status) {
    case "ready":
      return { kind: "play", state: "on", reason: null };
    case "blocked":
      return { kind: "play", state: "off", reason: game.reason };
    case "starting":
      return { kind: "play", state: "starting", reason: null };
    case "playing":
    case "stopping":
      return { kind: "stop", stopping: game.status === "stopping" };
    case "checking":
      return { kind: "play", state: "checking", reason: null };
  }
}

/**
 * The profile header's main action (ADR-008): Stop while this profile's game runs, Sign in to play while signed out,
 * Play for an installed version as the game check allows, else Download with the reason it is off, if it is. An
 * installed version with a launch file missing or wrong is downloaded again, which brings only that file.
 */
export function mainAction({
  account,
  terms,
  download,
  version,
  installed,
  game,
  deleting = false,
  importing = false,
}: {
  account: GoogleAccountState;
  terms: Terms;
  download: DownloadState;
  version: string | null;
  installed: readonly string[] | null;
  game: GameView;
  /** Whether a game version is being deleted. */
  deleting?: boolean;
  /** Whether a game version is being imported. */
  importing?: boolean;
}): MainAction {
  if (account.status === "loading") return { kind: "checking" };
  // A running game is stopped from here whatever else has changed since it started.
  if (game.status === "starting" || game.status === "playing" || game.status === "stopping") return play(game);
  if (account.status === "signed_out" || account.status === "signing_in") {
    return { kind: "sign_in", waiting: account.status === "signing_in" };
  }
  if (version === null) {
    return downloadAction(true, { reason: line(CHOOSE_VERSION, "muted", { beside: true }) });
  }
  if (game.status !== "missing_files" && installed?.includes(version)) return play(game);

  const mine = download.status !== "idle" && download.name === version ? download : null;
  if (mine?.status === "running") return downloadAction(true, { busy: true, running: true });
  if (game.status !== "missing_files") {
    // Refused because the version is complete on this Mac; the installed list read again soon holds it too.
    if (mine?.status === "failed" && mine.kind === "already_installed") return play(game);
    // Finished, but the installed list that turns this into Play hasn't answered yet. An unreadable list never will.
    if (mine?.status === "finished") {
      return installed === null ? play(game) : downloadAction(true, { busy: true });
    }
  }

  // An account or terms reason comes first, as it still holds once the import ends.
  const block =
    downloadBlock(account, terms, download, deleting) ??
    (importing ? { text: WAIT_FOR_IMPORT, action: null, waiting: false } : null);
  if (block?.waiting) return downloadAction(true, { busy: true });
  if (block) {
    const reason =
      block.action === "review"
        ? line(block.text, "warning", { action: "review" })
        : block.action === "retry"
          ? line(block.text, "danger", { action: "retry", alert: true })
          : line(block.text, "muted");
    return downloadAction(true, { reason });
  }

  if (mine?.status === "failed") {
    // Terms failures are read again by the frame, and the terms' own reason replaces this one.
    if (mine.kind !== "terms_not_accepted" && mine.kind !== "terms_changed") {
      return downloadAction(false, {
        retry: true,
        reason: line(downloadFailureLines[mine.kind], "danger", { alert: true }),
      });
    }
  }
  return downloadAction(false);
}
