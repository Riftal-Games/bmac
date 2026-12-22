import { DropdownMenu } from "radix-ui";
import type { ContentItemKind } from "../ipc/content";
import { moreActions } from "./deleteText";
import { MoreIcon, TrashIcon } from "./icons";
import { MenuContent, MenuItem, menuTrigger } from "./menu";
import { DELETE } from "./profileText";

/**
 * A world's or pack's "…" button, with Delete. Delete is off, saying why, when `off` gives a reason, and off without
 * one while `held`. The button carries its item's kind and id, for focus to find it again after the confirmation.
 */
export function RowMenu({
  kind,
  id,
  name,
  off,
  held,
  onDelete,
}: {
  kind: ContentItemKind;
  id: string;
  name: string;
  off: string | null;
  held: boolean;
  onDelete: () => void;
}) {
  return (
    <DropdownMenu.Root>
      {/* A plain button: motion's tap gesture sends its own pointerdown on Enter, so the menu would toggle twice. */}
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          aria-label={moreActions(name)}
          data-row-kind={kind}
          data-row-id={id}
          className={menuTrigger}
        >
          <MoreIcon />
        </button>
      </DropdownMenu.Trigger>
      <MenuContent align="end">
        <MenuItem
          icon={<TrashIcon />}
          label={DELETE}
          tone="danger"
          disabled={off !== null || held}
          focusableWhenOff
          reason={off ?? undefined}
          onSelect={onDelete}
        />
      </MenuContent>
    </DropdownMenu.Root>
  );
}
