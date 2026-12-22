import { useEffect, useState } from "react";
import { contentIcon, type World } from "../ipc/content";

type Icons = ReadonlyMap<string, string>;

const none: Icons = new Map();

function withIcon(icons: Icons, id: string, url: string | null): Icons {
  if ((icons.get(id) ?? null) === url) return icons;
  const next = new Map(icons);
  if (url === null) next.delete(id);
  else next.set(id, url);
  return next;
}

/**
 * The preview images of `worlds`, as data URLs by world id, each added as it comes. Every new `worlds` array asks
 * once for each world with `hasIcon`; the images on screen stay until the new answers come. A null answer or a
 * failure takes the world's image away. `worlds` is null while no list shows, which drops every image, so one profile's
 * never appear beside another's.
 */
export function useWorldIcons(profileId: string, worlds: World[] | null): Icons {
  const [icons, setIcons] = useState(none);
  if (worlds === null && icons !== none) setIcons(none);

  useEffect(() => {
    let overtaken = false;
    for (const { id, hasIcon } of worlds ?? []) {
      if (!hasIcon) continue;
      const show = (url: string | null) => {
        if (!overtaken) setIcons((current) => withIcon(current, id, url));
      };
      contentIcon(profileId, "world", id).then(show, () => show(null));
    }
    return () => {
      overtaken = true;
    };
  }, [profileId, worlds]);

  return icons;
}
