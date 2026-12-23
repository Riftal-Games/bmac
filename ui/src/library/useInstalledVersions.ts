import { versionsInstalled, type InstalledErrorKind } from "../ipc/versions";
import { useLoad } from "./useLoad";

/** The names of the game versions on this Mac, newest first. Call `refetch` after a download or a delete. */
export function useInstalledVersions() {
  return useLoad<string[], InstalledErrorKind>(versionsInstalled);
}
