import { useCallback, useEffect, useState } from "react";

export type Loaded<T, E> = { status: "loading" } | { status: "ready"; value: T } | { status: "error"; kind: E };

/**
 * Calls `load` once on mount and again on each `refetch` or `retry`. `refetch` keeps what is on screen until the
 * answer comes; `retry` shows loading first. Only the newest request's answer is kept. `load` must be stable.
 */
export function useLoad<T, E>(load: () => Promise<T>) {
  const [state, setState] = useState<Loaded<T, E>>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    let overtaken = false;
    load().then(
      (value) => {
        if (!overtaken) setState({ status: "ready", value });
      },
      (kind: E) => {
        if (!overtaken) setState({ status: "error", kind });
      },
    );
    return () => {
      overtaken = true;
    };
  }, [load, attempt]);

  const refetch = useCallback(() => setAttempt((current) => current + 1), []);
  const retry = useCallback(() => {
    setState({ status: "loading" });
    setAttempt((current) => current + 1);
  }, []);

  return { state, refetch, retry };
}
