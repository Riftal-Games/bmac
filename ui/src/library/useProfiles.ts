import { profilesList, type Profile, type ProfileErrorKind } from "../ipc/profiles";
import { useLoad } from "./useLoad";

/** The launcher's profiles, in creation order. Call `refetch` after changing one. */
export function useProfiles() {
  return useLoad<Profile[], ProfileErrorKind>(profilesList);
}
