import { useEffect, useState } from "react";
import { appVersion } from "./ipc/app";

export type VersionState =
  | { status: "loading" }
  | { status: "ready"; version: string }
  | { status: "error"; message: string };

export function useAppVersion(): VersionState {
  const [state, setState] = useState<VersionState>({ status: "loading" });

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
  }, []);

  return state;
}
