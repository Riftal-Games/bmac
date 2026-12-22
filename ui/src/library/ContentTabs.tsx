import { motion } from "motion/react";
import { Tabs } from "radix-ui";
import { useId, useMemo, useRef, type ReactNode } from "react";
import { Spinner } from "../google/Spinner";
import { contentPacks, contentWorlds, type Pack, type PackKind } from "../ipc/content";
import { Empty, LoadFailed } from "./contentParts";
import { AddOnIcon, ImportIcon, ResourcePackIcon, WorldIcon } from "./icons";
import { IMPORT, importFailure } from "./importText";
import { ease, focusRing } from "./motion";
import { PackList, PacksOutline } from "./PackList";
import { useContentIcons } from "./useContentIcons";
import { useContentList } from "./useContentList";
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

/** The one button that imports into any tab. It stays focusable while it is off. */
function ImportButton({
  busy,
  playing,
  describedBy,
  onPress,
}: {
  busy: boolean;
  playing: boolean;
  describedBy: string | undefined;
  onPress: () => void;
}) {
  const off = busy || playing;
  return (
    <motion.button
      type="button"
      aria-disabled={off || undefined}
      aria-busy={busy || undefined}
      aria-describedby={describedBy}
      onClick={onPress}
      whileTap={off ? undefined : { scale: 0.97 }}
      className={`flex h-(--control-height) shrink-0 items-center gap-2 rounded-md border border-border px-4 text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface aria-disabled:text-text-muted aria-disabled:hover:border-border aria-disabled:hover:bg-transparent ${
        busy ? "cursor-progress" : "aria-disabled:cursor-not-allowed"
      } ${focusRing}`}
    >
      {busy ? (
        <span aria-hidden className="flex size-4 items-center justify-center">
          <Spinner />
        </span>
      ) : (
        <ImportIcon />
      )}
      {IMPORT}
    </motion.button>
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
 * ends (`playing` turns false) and after an import.
 */
export function ContentTabs({
  profileId,
  playing,
  imports,
}: {
  profileId: string;
  playing: boolean;
  imports: ImportControl;
}) {
  const { tab, setTab, busy, failure, revision } = imports;
  const indicator = useId();
  const failureId = useId();

  const worlds = useContentList(contentWorlds, profileId, playing, revision);
  const worldList = worlds.state.status === "ready" ? worlds.state.value : null;
  const worldIcons = useContentIcons(profileId, "world", worldList);

  // One list holds both kinds of pack, so the two pack tabs share its load.
  const packs = useContentList(contentPacks, profileId, playing, revision);
  const packList = packs.state.status === "ready" ? packs.state.value : null;
  const addOns = usePacksOfKind(packList, "behavior_pack");
  const addOnIcons = useContentIcons(profileId, "behavior_pack", addOns);
  const resourcePacks = usePacksOfKind(packList, "resource_pack");
  const resourcePackIcons = useContentIcons(profileId, "resource_pack", resourcePacks);

  return (
    <Tabs.Root
      value={tab}
      onValueChange={(value) => setTab(value as ContentTab)}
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
        <ImportButton
          busy={busy}
          playing={playing}
          describedBy={failure ? failureId : undefined}
          onPress={imports.start}
        />
      </div>
      {failure && (
        <motion.p
          key={failure.shown}
          id={failureId}
          role="alert"
          initial={{ opacity: 0, y: -4 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.22, ease }}
          className={`flex items-center justify-end gap-2 text-sm ${
            failure.kind === "playing" ? "text-warning" : "text-danger"
          }`}
        >
          <span
            aria-hidden
            className={`size-1.5 shrink-0 rounded-full ${
              failure.kind === "playing" ? "bg-warning" : "bg-danger shadow-[var(--glow-danger)]"
            }`}
          />
          {importFailure(failure.kind)}
        </motion.p>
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
        {(list) => <WorldsTable worlds={list} icons={worldIcons} />}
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
        {(list) => <PackList packs={list} icons={addOnIcons} icon={<AddOnIcon size={18} />} />}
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
        {(list) => <PackList packs={list} icons={resourcePackIcons} icon={<ResourcePackIcon size={18} />} />}
      </ContentPanel>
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
