import { useCallback, useEffect, useRef, useState } from "react";
import { versionsDownload, versionsDownloadCancel, type DownloadErrorKind, type DownloadEvent } from "../ipc/versions";
import { overall } from "./downloadText";

export type FileProgress = { file: string; done: number; total: number };

export type DownloadState =
  | { status: "idle" }
  | {
      status: "running";
      name: string;
      phase: "starting" | "downloading" | "extracting";
      /** Each file's bytes as last reported, one entry per file, in the order they first reported. */
      files: FileProgress[];
      /** The planned bytes of the whole download, until `planned` arrives null. */
      planned: number | null;
      /** The file the last progress event named: the one being fetched now. */
      current: string | null;
      /** The percent the bar shows once a plan is known, which never goes back while the total grows. */
      shown: number;
      cancelling: boolean;
    }
  | { status: "finished"; name: string }
  | { status: "failed"; name: string; kind: DownloadErrorKind }
  | { status: "cancelled"; name: string };

/** How long a download whose command returned may still deliver its last event before it counts as failed. */
const LAST_EVENT_GRACE_MS = 2_000;

function isLast(event: DownloadEvent): event is Extract<DownloadEvent, { event: "finished" | "failed" | "cancelled" }> {
  return event.event === "finished" || event.event === "failed" || event.event === "cancelled";
}

function ending(name: string, event: Extract<DownloadEvent, { event: "finished" | "failed" | "cancelled" }>): DownloadState {
  switch (event.event) {
    case "finished":
      return { status: "finished", name };
    case "failed":
      return { status: "failed", name, kind: event.kind };
    case "cancelled":
      return { status: "cancelled", name };
  }
}

function percent(files: readonly FileProgress[], planned: number | null): number {
  const { done, total } = overall(files, planned);
  return total > 0 ? Math.min(100, Math.floor((done / total) * 100)) : 0;
}

type Running = Extract<DownloadState, { status: "running" }>;

// Without a plan there is no measured total, so the bar stays busy and nothing is held. With one, a total that grows,
// from a later plan or files that outgrow it, would pull the bar back; the bar holds instead until the bytes catch up.
function advance(state: Running, change: Partial<Running>): Running {
  const next = { ...state, ...change, phase: "downloading" as const };
  if (next.planned === null) return next;
  return { ...next, shown: Math.max(state.shown, percent(next.files, next.planned)) };
}

function step(state: DownloadState, event: Exclude<DownloadEvent, { event: "finished" | "failed" | "cancelled" }>): DownloadState {
  if (state.status !== "running") return state;
  switch (event.event) {
    case "started":
      return state;
    case "planned":
      return advance(state, { planned: event.total });
    case "progress": {
      const known = state.files.some((file) => file.file === event.file);
      const next = { file: event.file, done: event.done, total: event.total };
      const files = known ? state.files.map((file) => (file.file === event.file ? next : file)) : [...state.files, next];
      return advance(state, { files, current: event.file });
    }
    case "extracting":
      return { ...state, phase: "extracting", cancelling: false };
  }
}

/**
 * The one game version download the screen runs at a time, and how the last one ended. Retrying is starting again:
 * the backend resumes the partly downloaded files. A download still running when the screen goes away is cancelled.
 */
export function useDownload(): {
  state: DownloadState;
  start: (name: string) => void;
  cancel: () => void;
  forget: (name: string) => void;
} {
  const [state, setState] = useState<DownloadState>({ status: "idle" });
  // Refs, not state: two clicks can land before React re-renders, and the unmount cleanup needs the current name.
  const running = useRef<string | null>(null);
  const runs = useRef(0);

  useEffect(
    () => () => {
      const name = running.current;
      if (name === null) return;
      running.current = null;
      runs.current += 1;
      void versionsDownloadCancel(name).catch(() => {});
    },
    [],
  );

  const start = useCallback((name: string) => {
    if (running.current !== null) return;
    running.current = name;
    const run = ++runs.current;
    // `ended`: this run's ending is on screen. `timedOut`: that ending is the grace timer's `internal`, which a last
    // event arriving later still replaces.
    let ended = false;
    let timedOut = false;
    const end = (next: DownloadState) => {
      if (runs.current !== run) return;
      running.current = null;
      setState(next);
    };
    setState({
      status: "running",
      name,
      phase: "starting",
      files: [],
      planned: null,
      current: null,
      shown: 0,
      cancelling: false,
    });

    const onEvent = (event: DownloadEvent) => {
      if (runs.current !== run || (ended && !timedOut)) return;
      if (isLast(event)) {
        ended = true;
        timedOut = false;
        end(ending(name, event));
      } else if (!ended) {
        setState((current) => step(current, event));
      }
    };
    versionsDownload(name, onEvent).then(
      () => {
        // The channel may deliver the last event after the command has returned.
        setTimeout(() => {
          if (ended) return;
          ended = true;
          timedOut = true;
          end({ status: "failed", name, kind: "internal" });
        }, LAST_EVENT_GRACE_MS);
      },
      (kind: DownloadErrorKind) => {
        ended = true;
        end({ status: "failed", name, kind });
      },
    );
  }, []);

  const name = state.status === "running" ? state.name : null;
  const cancel = useCallback(() => {
    if (name === null) return;
    setState((current) => (current.status === "running" ? { ...current, cancelling: true } : current));
    // A cancel the backend refuses leaves the download running, so Cancel comes back.
    versionsDownloadCancel(name).catch(() =>
      setState((current) => (current.status === "running" ? { ...current, cancelling: false } : current)),
    );
  }, [name]);

  // How `name`'s download ended says nothing once the version is deleted: a finished one would hold the header busy
  // and a refused "already downloaded" one would offer Play.
  const forget = useCallback((name: string) => {
    setState((current) =>
      current.status !== "idle" && current.status !== "running" && current.name === name ? { status: "idle" } : current,
    );
  }, []);

  return { state, start, cancel, forget };
}
