import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  versionsImport,
  versionsImportApks,
  type ApkImportError,
  type InstalledErrorKind,
  type VersionImportErrorKind,
} from "../ipc/versions";
import type { Loaded } from "./useLoad";
import { apkImportFailure, importVersionFailures, SAID_MS } from "./versionText";

type Installed = Loaded<string[], InstalledErrorKind>;
// `answeredOn` is the installed list on screen when the backend answered, null until then.
type Run = { answeredOn: Installed | null };
export type ImportSource = "folder" | "apks";
/** Whether Google Play lets this player in: `open` with an account signed in and its terms settled. */
export type PlayAccess = { signedOut: boolean; open: boolean };
// `blocked` has no line of its own: whatever keeps Google Play shut now says why. A line that says to sign out turns
// into it once the player has.
type Failure = { line: string; signOut: boolean } | "blocked";

/**
 * The one version import the app runs at a time, and how it failed. The frame owns it, so leaving Settings neither
 * ends nor forgets it. An import counts as running until the installed list read after its answer lands, so the
 * version and the button come back together; a cancelled panel ends it at once.
 *
 * A failure shows once the import is no longer running, as `failure`'s line, or as `blocked` while Google Play stays
 * shut. It waits until Settings has shown it (`takeNews`), and then goes when Settings is left (`shown` turns false).
 * Another import or a version's Delete ends it too, and `blocked` also ends once Google Play lets the player in. A terms
 * failure only reads Google Play's terms again, so the player can accept them.
 */
export function useImportVersion(
  installed: Installed,
  refetchInstalled: () => void,
  shown: boolean,
  readTermsAgain: () => void,
  access: PlayAccess,
) {
  const [run, setRun] = useState<Run | null>(null);
  const [failure, setFailure] = useState<Failure | null>(null);
  const [imported, setImported] = useState<string | null>(null);
  // Whether the failure has yet to be on screen.
  const [unseen, setUnseen] = useState(false);
  const [wasShown, setWasShown] = useState(shown);
  // A ref as well: two presses can land before the next render.
  const calling = useRef(false);
  const latest = useRef(installed);
  useLayoutEffect(() => {
    latest.current = installed;
  }, [installed]);

  if (run !== null && run.answeredOn !== null && run.answeredOn !== installed) setRun(null);
  if (wasShown !== shown) {
    setWasShown(shown);
    if (!shown && !unseen) setFailure(null);
  }
  if (failure === "blocked") {
    if (access.open) setFailure(null);
  } else if (failure?.signOut && access.signedOut) {
    setFailure("blocked");
  }

  useEffect(() => {
    if (imported === null) return;
    const timer = setTimeout(() => setImported(null), SAID_MS);
    return () => clearTimeout(timer);
  }, [imported]);

  const start = (source: ImportSource) => {
    if (calling.current) return;
    calling.current = true;
    setFailure(null);
    setImported(null);
    setRun({ answeredOn: null });
    const answered = () => {
      calling.current = false;
      setRun({ answeredOn: latest.current });
      refetchInstalled();
    };
    const done = (name: string | null) => {
      if (name !== null) {
        setImported(name);
        return answered();
      }
      calling.current = false;
      setRun(null);
    };
    const failed = (next: Failure) => {
      setFailure(next);
      setUnseen(true);
      answered();
    };
    if (source === "folder") {
      versionsImport().then(done, (kind: VersionImportErrorKind) =>
        failed({ line: importVersionFailures[kind], signOut: false }),
      );
      return;
    }
    versionsImportApks().then(done, (error: ApkImportError) => {
      const line = apkImportFailure(error);
      if (line !== null) return failed({ line, signOut: error.kind === "not_signed_in" });
      readTermsAgain();
      failed("blocked");
    });
  };

  return {
    running: run !== null,
    failure: run === null && failure !== "blocked" ? (failure?.line ?? null) : null,
    blocked: run === null && failure === "blocked",
    start,
    /** The version the last import added, once the list with it has landed. */
    finished: run === null ? imported : null,
    /** Whether the failure is being shown for the first time; asking marks it seen. */
    takeNews: () => {
      setUnseen(false);
      return unseen;
    },
    clearOutcome: () => {
      setFailure(null);
      setImported(null);
    },
  };
}

export type VersionImport = ReturnType<typeof useImportVersion>;
