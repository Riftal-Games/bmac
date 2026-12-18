import { useCallback, useRef, useState } from "react";
import { profilesSetVersion, type Profile, type ProfileErrorKind } from "../ipc/profiles";

// A choice is drawn over the list it was made on. A newer list comes from the backend after the save, so it
// already holds the choice, and a choice never hides a later change made elsewhere.
type Change = { base: Profile[]; id: string; version: string; saving: boolean };

/**
 * Sets a profile's game version. The choice shows at once in `profiles`; a failed save takes it back and leaves
 * `failure` for that profile. `refetch` reloads the profiles once the save is stored. Choices made while a save
 * runs are ignored.
 */
export function useChooseVersion(listed: Profile[] | null, refetch: () => void) {
  const [change, setChange] = useState<Change | null>(null);
  const [failure, setFailure] = useState<{ id: string; kind: ProfileErrorKind } | null>(null);
  const busy = useRef(false);

  const choose = useCallback(
    (id: string, version: string) => {
      if (busy.current || listed === null) return;
      busy.current = true;
      setFailure(null);
      setChange({ base: listed, id, version, saving: true });
      profilesSetVersion(id, version).then(
        (saved) => {
          busy.current = false;
          setChange({ base: listed, id, version: saved.version ?? version, saving: false });
          refetch();
        },
        (kind: ProfileErrorKind) => {
          busy.current = false;
          setChange(null);
          setFailure({ id, kind });
          if (kind === "unknown_profile") refetch();
        },
      );
    },
    [listed, refetch],
  );

  const drawn = change !== null && change.base === listed ? change : null;
  const profiles =
    listed && drawn
      ? listed.map((profile) => (profile.id === drawn.id ? { ...profile, version: drawn.version } : profile))
      : listed;

  return {
    profiles,
    choose,
    savingId: drawn?.saving ? drawn.id : null,
    failure,
  };
}
