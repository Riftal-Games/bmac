import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import type { GameCheck } from "../game/gameView";
import { versionsDelete, type InstalledErrorKind, type VersionDeleteErrorKind } from "../ipc/versions";
import type { Loaded } from "./useLoad";
import { SAID_MS } from "./versionText";

type Installed = Loaded<string[], InstalledErrorKind>;
// `answeredOn` is the installed list on screen when the backend answered, null until then.
type Run = { name: string; answeredOn: Installed | null };
// `refusedOn` marks a refusal for a running game: it is the game check from before, which the line outlasts.
type Failure = { name: string; kind: VersionDeleteErrorKind; refusedOn: GameCheck | null };

/**
 * The one version delete the app runs at a time: its confirmation, the call and how it failed. The frame owns it, so
 * leaving Settings neither ends nor forgets it. A delete counts as running until the installed list read after its
 * answer lands, so its row never offers itself again in between. `onAnswer` runs as the backend answers.
 *
 * A failure waits until Settings has shown it (`takeNews`), and then goes when Settings is left (`shown` turns false).
 * Pressing Delete, another import, or its version finishing a download (`downloaded`) or leaving the list ends it too.
 */
export function useDeleteVersion(
  installed: Installed,
  refetchInstalled: () => void,
  onAnswer: (name: string) => void,
  shown: boolean,
  downloaded: string | null,
) {
  const [asked, setAsked] = useState<string | null>(null);
  const [run, setRun] = useState<Run | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [done, setDone] = useState<string | null>(null);
  // Whether the failure has yet to be on screen.
  const [unseen, setUnseen] = useState(false);
  const [wasShown, setWasShown] = useState(shown);
  // Counts the deletes refused for a running game, each of which checks the game again.
  const [refusals, setRefusals] = useState(0);
  // A ref as well: two presses can land before the next render.
  const calling = useRef(false);
  const latest = useRef(installed);
  useLayoutEffect(() => {
    latest.current = installed;
  }, [installed]);

  if (asked !== null && !(installed.status === "ready" && installed.value.includes(asked))) setAsked(null);
  if (run !== null && run.answeredOn !== null && run.answeredOn !== installed) setRun(null);
  if (wasShown !== shown) {
    setWasShown(shown);
    if (!shown && !unseen) setFailure(null);
  }
  if (failure !== null && failure.name === downloaded) setFailure(null);
  // A line leaves the player nothing to do about a version that is off the list. A `disk` failure may or may not have
  // taken it off, so its line waits for the list read after it.
  const offList = installed.status === "ready" && failure !== null && !installed.value.includes(failure.name);
  if (run === null && offList) setFailure(null);

  useEffect(() => {
    if (done === null) return;
    const timer = setTimeout(() => setDone(null), SAID_MS);
    return () => clearTimeout(timer);
  }, [done]);

  const confirm = (check: RefObject<GameCheck>) => {
    const name = asked;
    if (name === null || calling.current) return;
    calling.current = true;
    setAsked(null);
    setFailure(null);
    setDone(null);
    setRun({ name, answeredOn: null });
    const answered = (kind: VersionDeleteErrorKind | null) => {
      calling.current = false;
      // A version already gone is what the player asked for.
      if (kind !== null && kind !== "unknown_version") {
        setFailure({ name, kind, refusedOn: kind === "playing" ? check.current : null });
        if (kind === "playing") setRefusals((count) => count + 1);
        setUnseen(true);
      } else {
        setDone(name);
      }
      onAnswer(name);
      setRun({ name, answeredOn: latest.current });
      refetchInstalled();
    };
    versionsDelete(name).then(
      () => answered(null),
      (kind: VersionDeleteErrorKind) => answered(kind),
    );
  };

  return {
    /** The version the open confirmation names. */
    asked,
    /** The version being deleted. */
    running: run?.name ?? null,
    failure: failure?.kind === "disk" && run !== null ? null : failure,
    /** The version the last delete removed, once the list without it has landed. */
    finished: run === null ? done : null,
    /** Whether the failure is being shown for the first time; asking marks it seen. */
    takeNews: () => {
      setUnseen(false);
      return unseen;
    },
    refusals,
    ask: (name: string) => {
      setFailure(null);
      setAsked(name);
    },
    cancel: () => setAsked(null),
    confirm,
    clearOutcome: () => {
      setFailure(null);
      setDone(null);
    },
  };
}

export type VersionDeletion = ReturnType<typeof useDeleteVersion>;
