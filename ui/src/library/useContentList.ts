import { useCallback, useEffect, useState } from "react";
import type { ContentErrorKind } from "../ipc/content";
import type { Loaded } from "./useLoad";

type Request = { profileId: string; playing: boolean; selection: number; attempt: number };

/**
 * What `load` lists for profile `profileId`. It loads when the profile is selected, showing loading until it comes,
 * and again when its game ends (`playing` turns false), keeping the list on screen until the new one comes, since a
 * game saves its content as it quits. `retry` shows loading first. Only the newest request's answer is kept. `load`
 * must be stable and reject with a {@link ContentErrorKind}.
 */
export function useContentList<T>(load: (profileId: string) => Promise<T[]>, profileId: string, playing: boolean) {
  const [request, setRequest] = useState<Request>({ profileId, playing, selection: 0, attempt: 0 });
  const [answer, setAnswer] = useState<{ selection: number; loaded: Loaded<T[], ContentErrorKind> } | null>(null);

  // Adjusted while rendering, so a newly selected profile never draws a frame with the last profile's list.
  if (request.profileId !== profileId || request.playing !== playing) {
    const selected = request.profileId !== profileId;
    const ended = !selected && request.playing && !playing;
    setRequest({
      profileId,
      playing,
      selection: request.selection + (selected ? 1 : 0),
      attempt: request.attempt + (ended ? 1 : 0),
    });
  }

  const { selection, attempt } = request;
  useEffect(() => {
    let overtaken = false;
    load(profileId).then(
      (items) => {
        if (!overtaken) setAnswer({ selection, loaded: { status: "ready", value: items } });
      },
      (kind: ContentErrorKind) => {
        if (!overtaken) setAnswer({ selection, loaded: { status: "error", kind } });
      },
    );
    return () => {
      overtaken = true;
    };
  }, [load, profileId, selection, attempt]);

  const retry = useCallback(() => {
    setAnswer(null);
    setRequest((current) => ({ ...current, attempt: current.attempt + 1 }));
  }, []);

  const state: Loaded<T[], ContentErrorKind> =
    answer !== null && answer.selection === selection ? answer.loaded : { status: "loading" };
  return { state, retry };
}
