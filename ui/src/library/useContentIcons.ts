import { useEffect, useState } from "react";
import { contentIcon, type ContentItemKind } from "../ipc/content";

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
 * The pictures of `items`, all of one `kind`, as data URLs by item id, each added as it comes. Every new `items` array
 * asks once for each item with `hasIcon`; the images on screen stay until the new answers come. A null answer or a
 * failure takes the item's image away. `items` is null while no list shows, which drops every image, so one profile's
 * never appear beside another's.
 */
export function useContentIcons(
  profileId: string,
  kind: ContentItemKind,
  items: readonly { id: string; hasIcon: boolean }[] | null,
): Icons {
  const [icons, setIcons] = useState(none);
  if (items === null && icons !== none) setIcons(none);

  useEffect(() => {
    let overtaken = false;
    for (const { id, hasIcon } of items ?? []) {
      if (!hasIcon) continue;
      const show = (url: string | null) => {
        if (!overtaken) setIcons((current) => withIcon(current, id, url));
      };
      contentIcon(profileId, kind, id).then(show, () => show(null));
    }
    return () => {
      overtaken = true;
    };
  }, [profileId, kind, items]);

  return icons;
}
