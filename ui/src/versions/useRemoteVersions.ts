import { useCallback, useEffect, useState } from "react";
import { versionsRemote, type RemoteVersion } from "../ipc/versions";

export type RemoteVersionsState =
  | { status: "loading" }
  | { status: "ready"; versions: RemoteVersion[] }
  | { status: "error"; message: string };

/**
 * The remote releases that run on this Mac, fetched again on every retry. Never betas or versions that won't run here
 * (Nasir, 2026-12-18).
 */
export function useRemoteVersions(): { state: RemoteVersionsState; retry: () => void } {
  const [state, setState] = useState<RemoteVersionsState>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    // An answer for an attempt already replaced by a retry must not replace the current one.
    let cancelled = false;
    versionsRemote(false).then(
      (versions) => {
        if (!cancelled) setState({ status: "ready", versions });
      },
      (error: unknown) => {
        if (!cancelled) setState({ status: "error", message: String(error) });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [attempt]);

  const retry = useCallback(() => {
    setState({ status: "loading" });
    setAttempt((current) => current + 1);
  }, []);

  return { state, retry };
}
