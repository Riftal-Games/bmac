import { useLayoutEffect, useRef, useState } from "react";
import { versionsImport, type InstalledErrorKind, type VersionImportErrorKind } from "../ipc/versions";
import type { Loaded } from "./useLoad";

type Installed = Loaded<string[], InstalledErrorKind>;
// `answeredOn` is the installed list on screen when the backend answered, null until then.
type Run = { answeredOn: Installed | null };

/**
 * The one version import the app runs at a time, and how it failed. The frame owns it, so leaving Settings neither
 * ends nor forgets it. An import counts as running until the installed list read after its answer lands, so the
 * version and the button come back together; a cancelled panel ends it at once.
 *
 * A failure shows once the import is no longer running. It lasts until Import is pressed again, a version's Delete is
 * pressed, or Settings is left (`shown` turns false) with the line up.
 */
export function useImportVersion(installed: Installed, refetchInstalled: () => void, shown: boolean) {
  const [run, setRun] = useState<Run | null>(null);
  const [failure, setFailure] = useState<VersionImportErrorKind | null>(null);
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

  const start = () => {
    if (calling.current) return;
    calling.current = true;
    setFailure(null);
    setRun({ answeredOn: null });
    const answered = () => {
      calling.current = false;
      setRun({ answeredOn: latest.current });
      refetchInstalled();
    };
    versionsImport().then(
      (name) => {
        if (name !== null) return answered();
        calling.current = false;
        setRun(null);
      },
      (kind: VersionImportErrorKind) => {
        setFailure(kind);
        answered();
      },
    );
  };

  return {
    running: run !== null,
    failure: run === null ? failure : null,
    start,
    clearFailure: () => setFailure(null),
  };
}

export type VersionImport = ReturnType<typeof useImportVersion>;
