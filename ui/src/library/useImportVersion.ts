import { useLayoutEffect, useRef, useState } from "react";
import {
  versionsImport,
  versionsImportApks,
  type ApkImportError,
  type InstalledErrorKind,
  type VersionImportErrorKind,
} from "../ipc/versions";
import type { Loaded } from "./useLoad";
import { apkImportFailure, importVersionFailures } from "./versionText";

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
 * shut. It lasts until another import starts, a version's Delete is pressed, or Settings is left (`shown` turns false)
 * with it up; `blocked` also ends once Google Play lets the player in. A terms failure only reads Google Play's terms
 * again, so the player can accept them.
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
    if (!shown && run === null) setFailure(null);
  }

  if (failure === "blocked") {
    if (access.open) setFailure(null);
  } else if (failure?.signOut && access.signedOut) {
    setFailure("blocked");
  }

  const start = (source: ImportSource) => {
    if (calling.current) return;
    calling.current = true;
    setFailure(null);
    setRun({ answeredOn: null });
    const answered = () => {
      calling.current = false;
      setRun({ answeredOn: latest.current });
      refetchInstalled();
    };
    const done = (name: string | null) => {
      if (name !== null) return answered();
      calling.current = false;
      setRun(null);
    };
    const failed = (next: Failure) => {
      setFailure(next);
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
    clearFailure: () => setFailure(null),
  };
}

export type VersionImport = ReturnType<typeof useImportVersion>;
