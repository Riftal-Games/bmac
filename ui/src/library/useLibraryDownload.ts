import { useEffect, useState } from "react";
import { useDownload } from "../versions/useDownload";

/**
 * The frame's one download, shared by the profile header and Get the game, so only one runs at a time and switching
 * profiles or places never cancels it. When a download ends with the version on this Mac, finished or refused as
 * already there, the installed list is read again. A terms failure only reads Google Play's terms again, never
 * accepts them. `finishes` counts the downloads that finished, so the game can be checked again after each.
 */
export function useLibraryDownload(readTermsAgain: () => void, refetchInstalled: () => void) {
  const download = useDownload();
  const ended = download.state;
  // The state last counted, so each finished download counts once however often the frame redraws.
  const [counted, setCounted] = useState(ended);
  const [finishes, setFinishes] = useState(0);
  if (counted !== ended) {
    setCounted(ended);
    if (ended.status === "finished") setFinishes((count) => count + 1);
  }

  useEffect(() => {
    if (ended.status === "finished" || (ended.status === "failed" && ended.kind === "already_installed")) {
      refetchInstalled();
    }
    if (ended.status === "failed" && (ended.kind === "terms_not_accepted" || ended.kind === "terms_changed")) {
      readTermsAgain();
    }
  }, [ended, readTermsAgain, refetchInstalled]);

  return { ...download, finishes };
}
