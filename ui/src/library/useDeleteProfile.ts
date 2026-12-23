import { useRef, useState } from "react";
import { profilesDeleteWithData, profilesList, type Profile, type ProfileErrorKind } from "../ipc/profiles";

/**
 * The profile delete: its confirmation and the one call it makes, which removes the profile's data for good. The
 * confirmation is for the profile as `ask` was given it, whatever is selected or renamed after. It closes unused when
 * `listed`, the profiles on screen, no longer holds that profile; a running delete keeps it open until the answer.
 *
 * `onDeleted` runs when the profile is gone as asked, and must read the list again. After any other answer the list
 * is read here and by `refetch`, and `onFailed` gets it, or null when it can't be read, to tell whether the profile
 * is still there.
 */
export function useDeleteProfile(
  listed: Profile[] | null,
  refetch: () => void,
  onDeleted: (id: string) => void,
  onFailed: (profile: Profile, kind: ProfileErrorKind, left: Profile[] | null) => void,
) {
  const [asked, setAsked] = useState<Profile | null>(null);
  const [running, setRunning] = useState(false);
  // A ref as well: two presses can land before the next render.
  const calling = useRef(false);

  if (asked !== null && !running && listed !== null && !listed.some(({ id }) => id === asked.id)) setAsked(null);

  const confirm = () => {
    if (asked === null || calling.current) return;
    calling.current = true;
    setRunning(true);
    const finish = () => {
      calling.current = false;
      setRunning(false);
      setAsked(null);
    };
    const deleted = () => {
      finish();
      onDeleted(asked.id);
    };
    profilesDeleteWithData(asked.id).then(deleted, (kind: ProfileErrorKind) => {
      if (kind === "unknown_profile") {
        deleted();
        return;
      }
      refetch();
      const failed = (left: Profile[] | null) => {
        finish();
        onFailed(asked, kind, left);
      };
      profilesList().then(failed, () => failed(null));
    });
  };

  return { asked, running, ask: setAsked, cancel: () => setAsked(null), confirm };
}
