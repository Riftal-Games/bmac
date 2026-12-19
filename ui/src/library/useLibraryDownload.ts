import { useEffect, useState } from "react";
import type { InstalledErrorKind } from "../ipc/versions";
import type { Refusal } from "../versions/downloadText";
import { useDownload, type DownloadState } from "../versions/useDownload";
import type { Loaded } from "./useLoad";

type Installed = { state: Loaded<string[], InstalledErrorKind>; refetch: () => void };

/**
 * The frame's one download, shared by the profile header and Get the game, so only one runs at a time and switching
 * profiles or places never cancels it. When a download ends with the version on this Mac, the installed list is read
 * again. A terms failure only reads Google Play's terms again, never accepts them.
 *
 * `refusal` says how a download refused as already installed turned out: `pending` until the installed list answers,
 * then `installed` when it holds the version, else `unusable`.
 */
export function useLibraryDownload(readTermsAgain: () => void, installed: Installed) {
  const download = useDownload();
  const ended = download.state;
  const { refetch } = installed;
  // The installed list as it stood when the refusal came. Any other list is the refetch's answer.
  const [asked, setAsked] = useState<{ ended: DownloadState; before: Installed["state"] } | null>(null);
  const refused = ended.status === "failed" && ended.kind === "already_installed" ? ended : null;
  if (refused && asked?.ended !== refused) setAsked({ ended: refused, before: installed.state });

  useEffect(() => {
    if (ended.status === "finished" || (ended.status === "failed" && ended.kind === "already_installed")) refetch();
    if (ended.status === "failed" && (ended.kind === "terms_not_accepted" || ended.kind === "terms_changed")) {
      readTermsAgain();
    }
  }, [ended, readTermsAgain, refetch]);

  let refusal: Refusal | null = null;
  if (refused) {
    const answered = asked?.ended === refused && installed.state !== asked.before;
    if (!answered || installed.state.status === "loading") refusal = "pending";
    else if (installed.state.status === "ready" && installed.state.value.includes(refused.name)) refusal = "installed";
    else refusal = "unusable";
  }

  return { ...download, refusal };
}
