import { useCallback, useEffect, useState } from "react";
import { versionsRemote, type RemoteVersion } from "../ipc/versions";

export type RemoteVersionsState =
  | { status: "loading" }
  | { status: "ready"; versions: RemoteVersion[] }
  | { status: "error"; message: string };

/** The remote version list for the current view, fetched again on every view change and retry. */
export function useRemoteVersions(): {
  state: RemoteVersionsState;
  all: boolean;
  setAll: (all: boolean) => void;
  retry: () => void;
} {
  const [state, setState] = useState<RemoteVersionsState>({ status: "loading" });
  const [request, setRequest] = useState({ all: false, attempt: 0 });

  useEffect(() => {
    // An answer for a view the user has already left must not replace the current one.
    let cancelled = false;
    versionsRemote(request.all).then(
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
  }, [request]);

  const setAll = useCallback((all: boolean) => {
    setState({ status: "loading" });
    setRequest((current) => ({ all, attempt: current.attempt + 1 }));
  }, []);

  const retry = useCallback(() => {
    setState({ status: "loading" });
    setRequest((current) => ({ ...current, attempt: current.attempt + 1 }));
  }, []);

  return { state, all: request.all, setAll, retry };
}
