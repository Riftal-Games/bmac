import { useCallback, useEffect, useState } from "react";
import type { ContentErrorKind } from "../ipc/content";
import type { Loaded } from "./useLoad";

type Request = { profileId: string; playing: boolean; revision: number; selection: number; attempt: number };

/**
 * What `load` lists for profile `profileId`. It loads when the profile is selected, showing loading until it comes,
 * and again when its game ends (`playing` turns false), since a game saves its content as it quits, or when
 * `revision` changes. Both keep the list on screen until the new one comes, with `stale` true meanwhile. `retry` shows
 * loading first. Only the newest request's answer is kept. `remove` takes items known to be gone off the list on
 * screen. `load` must be stable and reject with a {@link ContentErrorKind}.
 */
export function useContentList<T>(
  load: (profileId: string) => Promise<T[]>,
  profileId: string,
  playing: boolean,
  revision: number,
) {
  const [request, setRequest] = useState<Request>({ profileId, playing, revision, selection: 0, attempt: 0 });
  const [answer, setAnswer] = useState<{
    selection: number;
    attempt: number;
    loaded: Loaded<T[], ContentErrorKind>;
  } | null>(null);

  // Adjusted while rendering, so a newly selected profile never draws a frame with the last profile's list.
  if (request.profileId !== profileId || request.playing !== playing || request.revision !== revision) {
    const selected = request.profileId !== profileId;
    const stale = !selected && ((request.playing && !playing) || request.revision !== revision);
    setRequest({
      profileId,
      playing,
      revision,
      selection: request.selection + (selected ? 1 : 0),
      attempt: request.attempt + (stale ? 1 : 0),
    });
  }

  const { selection, attempt } = request;
  useEffect(() => {
    let overtaken = false;
    load(profileId).then(
      (items) => {
        if (!overtaken) setAnswer({ selection, attempt, loaded: { status: "ready", value: items } });
      },
      (kind: ContentErrorKind) => {
        if (!overtaken) setAnswer({ selection, attempt, loaded: { status: "error", kind } });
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

  const remove = useCallback((gone: (item: T) => boolean) => {
    setAnswer((current) => {
      if (current?.loaded.status !== "ready") return current;
      const value = current.loaded.value.filter((item) => !gone(item));
      return { ...current, loaded: { status: "ready", value } };
    });
  }, []);

  const state: Loaded<T[], ContentErrorKind> =
    answer !== null && answer.selection === selection ? answer.loaded : { status: "loading" };
  // The list on screen is from before the newest request.
  const stale = answer !== null && answer.selection === selection && answer.attempt !== attempt;
  return { state, stale, retry, remove };
}
