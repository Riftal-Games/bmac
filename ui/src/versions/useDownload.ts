import { useCallback, useEffect, useRef, useState } from "react";
import { versionsDownload, versionsDownloadCancel, type DownloadErrorKind, type DownloadEvent } from "../ipc/versions";
import type { CopyResult } from "./downloadText";

export type FileProgress = { file: string; done: number; total: number };

export type DownloadState =
  | { status: "idle" }
  | {
      status: "running";
      name: string;
      phase: "starting" | "downloading" | "extracting";
      files: FileProgress[];
      cancelling: boolean;
    }
  | { status: "finished"; name: string; path: string; apksLeft: number }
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
      return { status: "finished", name, path: event.path, apksLeft: event.apksLeft };
    case "failed":
      return { status: "failed", name, kind: event.kind };
    case "cancelled":
      return { status: "cancelled", name };
  }
}

function step(state: DownloadState, event: Exclude<DownloadEvent, { event: "finished" | "failed" | "cancelled" }>): DownloadState {
  if (state.status !== "running") return state;
  switch (event.event) {
    case "started":
      return state;
    case "progress": {
      const known = state.files.some((file) => file.file === event.file);
      const next = { file: event.file, done: event.done, total: event.total };
      const files = known ? state.files.map((file) => (file.file === event.file ? next : file)) : [...state.files, next];
      return { ...state, phase: "downloading", files };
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
  copied: CopyResult;
  start: (name: string) => void;
  cancel: () => void;
  copyPath: () => void;
} {
  const [state, setState] = useState<DownloadState>({ status: "idle" });
  const [copied, setCopied] = useState<CopyResult>(null);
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
    setCopied(null);
    setState({ status: "running", name, phase: "starting", files: [], cancelling: false });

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

  const path = state.status === "finished" ? state.path : null;
  const copyPath = useCallback(() => {
    if (path === null) return;
    try {
      navigator.clipboard.writeText(path).then(
        () => setCopied("copied"),
        () => setCopied("failed"),
      );
    } catch {
      setCopied("failed");
    }
  }, [path]);

  return { state, copied, start, cancel, copyPath };
}
