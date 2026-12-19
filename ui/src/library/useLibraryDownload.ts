import { useEffect } from "react";
import { useDownload } from "../versions/useDownload";

/**
 * The frame's one download, shared by the profile header and Get the game, so only one runs at a time and switching
 * profiles or places never cancels it. When a download ends with the version on this Mac, finished or refused as
 * already there, the installed list is read again. A terms failure only reads Google Play's terms again, never
 * accepts them.
 */
export function useLibraryDownload(readTermsAgain: () => void, refetchInstalled: () => void) {
  const download = useDownload();
  const ended = download.state;

  useEffect(() => {
    if (ended.status === "finished" || (ended.status === "failed" && ended.kind === "already_installed")) {
      refetchInstalled();
    }
    if (ended.status === "failed" && (ended.kind === "terms_not_accepted" || ended.kind === "terms_changed")) {
      readTermsAgain();
    }
  }, [ended, readTermsAgain, refetchInstalled]);

  return download;
}
