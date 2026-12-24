import { motion } from "motion/react";
import { Tabs } from "radix-ui";
import { useEffect, useId, useLayoutEffect, useMemo, useRef, type FocusEvent, type ReactNode } from "react";
import { contentPacks, contentWorlds, type ContentItemKind, type Pack, type PackKind } from "../ipc/content";
import { ConfirmDelete } from "./ConfirmDelete";
import { Empty, LoadFailed } from "./contentParts";
import { ImportButton } from "./ImportButton";
import { deleteItemFailure } from "./deleteText";
import { AddOnIcon, ResourcePackIcon, WorldIcon } from "./icons";
import { IMPORT, importFailure } from "./importText";
import { ease, focusRing } from "./motion";
import { PackList, PacksOutline } from "./PackList";
import { deleteQuestion } from "./profileText";
import { RowMenu } from "./RowMenu";
import { useContentIcons } from "./useContentIcons";
import { useContentList } from "./useContentList";
import type { DeleteControl, DeleteTarget } from "./useDeleteContent";
import type { ImportControl } from "./useImport";
import type { Loaded } from "./useLoad";
import { WorldsOutline, WorldsTable } from "./WorldsTable";
import { WORLDS_FAILED } from "./worldText";

export type ContentTab = "worlds" | "add-ons" | "resource-packs";

const tabs: { value: ContentTab; label: string }[] = [
  { value: "worlds", label: "Worlds" },
  { value: "add-ons", label: "Add-ons" },
  { value: "resource-packs", label: "Resource packs" },
];

/** One failure line under the tab row: amber for what stopping the game clears, red for the rest. */
function TabLine({ id, warning, children }: { id?: string; warning: boolean; children: string }) {
  return (
    <motion.p
      id={id}
      role="alert"
      initial={{ opacity: 0, y: -4 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.22, ease }}
      className={`flex items-center justify-end gap-2 text-sm ${warning ? "text-warning" : "text-danger"}`}
    >
      <span
        aria-hidden
        className={`size-1.5 shrink-0 rounded-full ${warning ? "bg-warning" : "bg-danger shadow-[var(--glow-danger)]"}`}
      />
      <span className="min-w-0 break-words">{children}</span>
    </motion.p>
  );
}

/** The packs of one kind, in the order given, or null while there is no list. The array changes only with `packs`. */
function usePacksOfKind(packs: Pack[] | null, kind: PackKind): Pack[] | null {
  return useMemo(() => packs?.filter((pack) => pack.kind === kind) ?? null, [packs, kind]);
}

/** One tab's panel: the outline, the failure line, the empty line or the list, as `status` and `items` say. */
function ContentPanel<T>({
  value,
  status,
  items,
  onRetry,
  outline,
  failed,
  empty,
  icon,
  children,
}: {
  value: ContentTab;
  status: Loaded<unknown, unknown>["status"];
  items: T[] | null;
  onRetry: () => void;
  outline: ReactNode;
  failed: string;
  empty: string;
  icon: ReactNode;
  children: (items: T[]) => ReactNode;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const retry = () => {
    // Retry goes with the line, so focus waits on the panel for the list.
    panel.current?.focus();
    onRetry();
  };

  const listed = items !== null && items.length > 0;
  // A panel that holds rows or a button is reached through them, so it is not a tab stop of its own.
  const tabStop = status === "error" || listed ? -1 : 0;

  return (
    <Tabs.Content
      ref={panel}
      value={value}
      tabIndex={tabStop}
      className={`flex flex-1 flex-col rounded-md ${focusRing}`}
    >
      {status === "loading" ? (
        outline
      ) : status === "error" ? (
        <LoadFailed onRetry={retry}>{failed}</LoadFailed>
      ) : listed ? (
        children(items)
      ) : (
        <Empty icon={icon}>{empty}</Empty>
      )}
    </Tabs.Content>
  );
}

/**
 * The profile's content under its header, one tab each for worlds, add-ons and resource packs, with Import at the
 * end of the row. The tabs list `profileId`'s worlds, behaviour packs and resource packs, loaded again when its game
 * ends (`playing` turns false) and after an import or a delete. Each row's menu deletes it once confirmed, though not
 * while an import runs in this profile or a list is loading again: the item under an id can then be another one.
 */
export function ContentTabs({
  profileId,
  playing,
  imports,
  deletions,
}: {
  profileId: string;
  playing: boolean;
  imports: ImportControl;
  deletions: DeleteControl;
}) {
  const { tab, setTab, busy, failure, revision } = imports;
  const indicator = useId();
  const failureId = useId();
  const root = useRef<HTMLDivElement>(null);
  // The row button or panel that has focus, or had it until its menu or confirmation took it.
  const heldFocus = useRef<{ element: HTMLElement; row: { kind: string; index: number } | null } | null>(null);
  // The row the confirmation was opened from, and its last place in its tab's list.
  const origin = useRef<{ kind: ContentItemKind; id: string; index: number } | null>(null);
  // Both only ever grow, so the sum changes whenever either does.
  const stale = revision + deletions.revision;

  const worlds = useContentList(contentWorlds, profileId, playing, stale);
  const worldList = worlds.state.status === "ready" ? worlds.state.value : null;
  const worldIcons = useContentIcons(profileId, "world", worldList);

  // One list holds both kinds of pack, so the two pack tabs share its load.
  const packs = useContentList(contentPacks, profileId, playing, stale);
  const packList = packs.state.status === "ready" ? packs.state.value : null;
  const addOns = usePacksOfKind(packList, "behavior_pack");
  const addOnIcons = useContentIcons(profileId, "behavior_pack", addOns);
  const resourcePacks = usePacksOfKind(packList, "resource_pack");
  const resourcePackIcons = useContentIcons(profileId, "resource_pack", resourcePacks);

  const holds = ({ profileId: owner, kind, id, name }: DeleteTarget) => {
    if (owner !== profileId) return null;
    if (kind === "world") return worldList?.some((world) => world.id === id && world.name === name) ?? null;
    return packList?.some((pack) => pack.kind === kind && pack.id === id && pack.name === name) ?? null;
  };
  const unreadable = ({ kind }: DeleteTarget) => (kind === "world" ? worlds : packs).state.status === "error";
  // An import can put another pack under an id before the lists show it.
  const held = imports.importing || worlds.stale || packs.stale;

  // Before the browser takes input, so no press lands on a confirmation for an item the drawn list no longer holds.
  useLayoutEffect(() => {
    const from = origin.current;
    if (from !== null) {
      const list = from.kind === "world" ? worldList : from.kind === "behavior_pack" ? addOns : resourcePacks;
      const at = list?.findIndex((item) => item.id === from.id) ?? -1;
      if (at >= 0) from.index = at;
    }
    deletions.listed(holds, unreadable);
  });

  const rowMenu = (kind: ContentItemKind, { id, name }: { id: string; name: string }) => (
    <RowMenu
      kind={kind}
      id={id}
      name={name}
      off={deletions.off}
      held={held}
      onDelete={() => {
        origin.current = { kind, id, index: 0 };
        deletions.ask({ profileId, kind, id, name });
      }}
    />
  );

  const confirmDelete = () => {
    const target = deletions.pending;
    if (held || target === null || holds(target) !== true) return;
    deletions.confirm(({ kind, id }) => {
      if (kind === "world") worlds.remove((world) => world.id === id);
      else packs.remove((pack) => pack.kind === kind && pack.id === id);
    });
  };

  const rowButtons = (kind: string | undefined) =>
    [...(root.current?.querySelectorAll<HTMLElement>("[data-row-id]") ?? [])].filter(
      (button) => button.dataset.rowKind === kind,
    );
  const selectedTab = () => root.current?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');

  // The row's button, else the one now in its place, else the selected tab.
  const afterDelete = () => {
    const from = origin.current;
    const buttons = rowButtons(from?.kind);
    const target =
      buttons.find((button) => button.dataset.rowId === from?.id) ??
      buttons[Math.min(from?.index ?? 0, buttons.length - 1)] ??
      selectedTab();
    target?.focus();
  };

  // A reload can take the focused row away, and a change of tab its whole panel. Focus then goes to the row in its
  // place, or to the selected tab, rather than to nowhere.
  useLayoutEffect(() => {
    const last = heldFocus.current;
    if (last === null) return;
    const { element, row } = last;
    const left = element.closest('[role="tabpanel"]')?.getAttribute("data-state") === "inactive";
    if (element.isConnected && !left) {
      if (row) row.index = rowButtons(element.dataset.rowKind).indexOf(element);
      return;
    }
    heldFocus.current = null;
    const active = document.activeElement;
    if (active !== null && active !== document.body && active !== element) return;
    const buttons = left || !row ? [] : rowButtons(row.kind);
    (buttons[Math.min(row?.index ?? 0, buttons.length - 1)] ?? selectedTab())?.focus();
  });

  const trackFocus = ({ target }: FocusEvent<HTMLElement>) => {
    // A menu or a confirmation is drawn outside the tabs, and gives focus back to the row it came from.
    if (!root.current?.contains(target)) return;
    const kind = target.dataset.rowKind;
    heldFocus.current =
      kind !== undefined || target.getAttribute("role") === "tabpanel"
        ? { element: target, row: kind === undefined ? null : { kind, index: rowButtons(kind).indexOf(target) } }
        : null;
  };

  // Focus gone to another part of the window leaves the row behind, unless it is in that row's own menu or
  // confirmation, which give it back.
  useEffect(() => {
    const moved = ({ target }: Event) => {
      const last = heldFocus.current;
      if (last === null || !(target instanceof Element) || root.current?.contains(target)) return;
      if (target.closest('[role="menu"]')?.getAttribute("aria-labelledby") === last.element.id) return;
      if (deletions.pending !== null && target.closest('[role="alertdialog"]')) return;
      heldFocus.current = null;
    };
    document.addEventListener("focusin", moved);
    return () => document.removeEventListener("focusin", moved);
  });

  // Focus the player takes off a row that stays is not to be brought back.
  const forgetFocus = ({ target, relatedTarget }: FocusEvent<HTMLElement>) => {
    if (relatedTarget !== null) return;
    // Asked once the draw is over, as a row being taken away is still there while it blurs.
    queueMicrotask(() => {
      if (heldFocus.current?.element === target && target.isConnected && document.activeElement !== target) {
        heldFocus.current = null;
      }
    });
  };

  return (
    <Tabs.Root
      ref={root}
      value={tab}
      onValueChange={(value) => setTab(value as ContentTab)}
      onFocus={trackFocus}
      onBlur={forgetFocus}
      className="flex flex-1 flex-col gap-4"
    >
      <div className="flex items-center justify-between gap-3 border-b border-border pb-3">
        <Tabs.List aria-label="Profile content" className="flex items-center gap-1">
          {tabs.map(({ value, label }) => {
            const selected = tab === value;
            return (
              <Tabs.Trigger key={value} value={value} asChild>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.97 }}
                  className={`relative flex h-(--control-height) items-center rounded-sm px-3.5 text-sm transition-colors duration-(--duration-fast) ease-(--ease-out) ${
                    selected
                      ? "font-semibold text-text"
                      : "font-medium text-text-muted hover:bg-surface/50 hover:text-text"
                  } ${focusRing}`}
                >
                  {selected && (
                    <motion.span
                      aria-hidden
                      layoutId={indicator}
                      // Only a change of tab slides the pill. Without this it also trails the tab row whenever the
                      // header above grows or shrinks, as when the download card takes the main action's place.
                      layoutDependency={tab}
                      transition={{ duration: 0.26, ease }}
                      className="absolute inset-0 rounded-sm bg-surface"
                    />
                  )}
                  <span className="relative">{label}</span>
                </motion.button>
              </Tabs.Trigger>
            );
          })}
        </Tabs.List>
        {/* A delete for this profile is unanswered, which an import could put another item under. */}
        <ImportButton
          label={IMPORT}
          busy={busy}
          off={busy || playing || deletions.running}
          describedBy={failure ? failureId : undefined}
          onPress={() => {
            if (!deletions.running) imports.start();
          }}
        />
      </div>
      {failure && (
        <TabLine key={failure.shown} id={failureId} warning={failure.kind === "playing"}>
          {importFailure(failure.kind)}
        </TabLine>
      )}
      {deletions.failure && (
        <TabLine key={`delete-${deletions.failure.shown}`} warning={deletions.failure.kind === "playing"}>
          {deleteItemFailure(deletions.failure.kind, deletions.failure.target.name)}
        </TabLine>
      )}
      <ContentPanel
        value="worlds"
        status={worlds.state.status}
        items={worldList}
        onRetry={worlds.retry}
        outline={<WorldsOutline />}
        failed={WORLDS_FAILED}
        empty="No worlds yet"
        icon={<WorldIcon size={22} />}
      >
        {(list) => (
          <WorldsTable worlds={list} icons={worldIcons} menu={(world) => rowMenu("world", world)} />
        )}
      </ContentPanel>
      <ContentPanel
        value="add-ons"
        status={packs.state.status}
        items={addOns}
        onRetry={packs.retry}
        outline={<PacksOutline label="Loading add-ons" />}
        failed="Couldn't load add-ons"
        empty="No add-ons yet"
        icon={<AddOnIcon size={22} />}
      >
        {(list) => (
          <PackList
            packs={list}
            icons={addOnIcons}
            icon={<AddOnIcon size={18} />}
            menu={(pack) => rowMenu(pack.kind, pack)}
          />
        )}
      </ContentPanel>
      <ContentPanel
        value="resource-packs"
        status={packs.state.status}
        items={resourcePacks}
        onRetry={packs.retry}
        outline={<PacksOutline label="Loading resource packs" />}
        failed="Couldn't load resource packs"
        empty="No resource packs yet"
        icon={<ResourcePackIcon size={22} />}
      >
        {(list) => (
          <PackList
            packs={list}
            icons={resourcePackIcons}
            icon={<ResourcePackIcon size={18} />}
            menu={(pack) => rowMenu(pack.kind, pack)}
          />
        )}
      </ContentPanel>
      <ConfirmDelete
        question={deletions.pending && deleteQuestion(deletions.pending.name)}
        deleting={deletions.deleting}
        off={held && !deletions.deleting}
        onConfirm={confirmDelete}
        onCancel={deletions.cancel}
        onClosed={afterDelete}
      />
    </Tabs.Root>
  );
}

/** The tab row's outline, shown where the header's outline stands in for a profile. */
export function ContentTabsOutline({ pulse }: { pulse: boolean }) {
  const shade = pulse ? "animate-pulse bg-surface" : "bg-surface/50";
  return (
    <div aria-hidden className="flex items-center gap-2 border-b border-border pb-3">
      {["w-20", "w-22", "w-34"].map((width) => (
        <span key={width} className={`h-(--control-height) rounded-sm ${width} ${shade}`} />
      ))}
    </div>
  );
}
