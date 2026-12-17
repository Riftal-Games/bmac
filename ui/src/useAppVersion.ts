import { useCallback, useEffect, useState } from "react";
import { appVersion } from "./ipc/app";

export type VersionState =
  | { status: "loading" }
  | { status: "ready"; version: string }
  | { status: "error"; message: string };

export function useAppVersion(): { state: VersionState; retry: () => void } {
  const [state, setState] = useState<VersionState>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let cancelled = false;
    appVersion().then(
      (version) => {
        if (!cancelled) setState({ status: "ready", version });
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
    setAttempt((n) => n + 1);
  }, []);

  return { state, retry };
}
