import { motion, useReducedMotion } from "motion/react";
import { Tabs } from "radix-ui";
import { useId, useRef, useState, type ReactNode } from "react";
import type { World } from "../ipc/content";
import { AddOnIcon, ResourcePackIcon, WorldIcon } from "./icons";
import { ease, focusRing } from "./motion";
import { useWorldIcons } from "./useWorldIcons";
import { useWorlds } from "./useWorlds";
import { lastPlayedText, WORLDS_FAILED } from "./worldText";

export type ContentTab = "worlds" | "add-ons" | "resource-packs";

const tabs: { value: ContentTab; label: string; empty: string; icon: ReactNode }[] = [
  { value: "worlds", label: "Worlds", empty: "No worlds yet", icon: <WorldIcon size={22} /> },
  { value: "add-ons", label: "Add-ons", empty: "No add-ons yet", icon: <AddOnIcon size={22} /> },
  {
    value: "resource-packs",
    label: "Resource packs",
    empty: "No resource packs yet",
    icon: <ResourcePackIcon size={22} />,
  },
];

const columnHead = "h-9 border-b border-border px-3 text-left text-xs font-semibold tracking-[0.04em] text-text-muted uppercase";

function Empty({ icon, children }: { icon: ReactNode; children: string }) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.24, ease }}
      className="flex flex-1 flex-col items-center justify-center gap-3 py-16"
    >
      <span
        aria-hidden
        className="flex size-12 items-center justify-center rounded-md border border-border bg-tile-deep/60 text-text-faint"
      >
        {icon}
      </span>
      <p className="text-[15px] text-text-muted">{children}</p>
    </motion.div>
  );
}

// 16:9 at the height of mockup A1's tile. The tile and the preview share it, so names line up down the column and
// nothing moves when a preview comes.
const thumbnail = "aspect-video h-9 shrink-0 rounded-sm";

/** The table's outline while the worlds load: its header and three rows fading out, in the table's two columns. */
function WorldsOutline() {
  const reduced = useReducedMotion() ?? false;
  return (
    <div role="status" aria-label="Loading worlds" className="flex flex-col">
      <span aria-hidden className="flex h-9 items-center border-b border-border">
        <span className="flex-1 px-3">
          <span className="block h-2.5 w-14 rounded-full bg-surface/70" />
        </span>
        <span className="w-[28%] px-3">
          <span className="block h-2.5 w-20 rounded-full bg-surface/70" />
        </span>
      </span>
      {[0, 1, 2].map((row) => {
        const delay = { animationDelay: reduced ? undefined : `${row * 120}ms` };
        return (
          <span
            key={row}
            aria-hidden
            className="flex h-16 items-center border-b border-border/60"
            style={{ opacity: 1 - row * 0.25 }}
          >
            <span className="flex flex-1 items-center gap-3 px-3">
              <span className={`${thumbnail} animate-pulse bg-surface`} style={delay} />
              <span className="h-3 w-36 animate-pulse rounded-full bg-surface" style={delay} />
            </span>
            <span className="w-[28%] px-3">
              <span className="block h-3 w-16 animate-pulse rounded-full bg-surface/70" style={delay} />
            </span>
          </span>
        );
      })}
    </div>
  );
}

function WorldsFailed({ onRetry }: { onRetry: () => void }) {
  return (
    <motion.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.24, ease }}
      role="alert"
      className="flex flex-1 items-center justify-center gap-3 py-16"
    >
      <span className="flex items-center gap-2 text-sm text-danger">
        <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger shadow-[var(--glow-danger)]" />
        {WORLDS_FAILED}
      </span>
      <motion.button
        type="button"
        onClick={onRetry}
        whileTap={{ scale: 0.97 }}
        className={`flex h-(--control-height) shrink-0 items-center rounded-md border border-border px-4 text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface ${focusRing}`}
      >
        Retry
      </motion.button>
    </motion.div>
  );
}

/** A world's preview, faded in once it has loaded. Draws nothing for one that fails to decode. */
function WorldPreview({ src }: { src: string }) {
  const [drawn, setDrawn] = useState(false);
  const [broken, setBroken] = useState<string | null>(null);
  if (broken === src) return null;
  return (
    <img
      src={src}
      alt=""
      draggable={false}
      onLoad={() => setDrawn(true)}
      onError={() => {
        setBroken(src);
        setDrawn(false);
      }}
      className={`absolute inset-0 size-full bg-tile-deep object-cover transition-[opacity,scale] duration-(--duration-base) ease-(--ease-out) group-hover:scale-105 ${
        drawn ? "opacity-100" : "opacity-0"
      }`}
    />
  );
}

/** The world tile, under the world's preview when it has one. */
function WorldTile({ preview }: { preview: string | undefined }) {
  return (
    <span
      aria-hidden
      data-testid="world-tile"
      className={`${thumbnail} relative flex items-center justify-center overflow-hidden bg-tile-deep text-accent/80 transition-colors duration-(--duration-base) ease-(--ease-out) group-hover:bg-tile group-hover:text-accent`}
    >
      <WorldIcon size={18} />
      {preview !== undefined && <WorldPreview src={preview} />}
    </span>
  );
}

/** Mockup A1's table, with the two columns there is data for: the world and when it was last played. */
function WorldsTable({ worlds, icons }: { worlds: World[]; icons: ReadonlyMap<string, string> }) {
  const now = new Date();
  return (
    <table className="w-full table-fixed border-separate border-spacing-0 text-sm">
      <thead>
        <tr>
          <th scope="col" className={columnHead}>
            World
          </th>
          <th scope="col" className={`${columnHead} w-[28%]`}>
            Last played
          </th>
        </tr>
      </thead>
      <tbody>
        {worlds.map((world, index) => (
          <motion.tr
            key={world.id}
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.22, ease, delay: Math.min(index, 8) * 0.03 }}
            className="group transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/40"
          >
            <th scope="row" className="h-16 border-b border-border/60 px-3 text-left font-normal">
              <span className="flex min-w-0 items-center gap-3">
                <WorldTile preview={world.hasIcon ? icons.get(world.id) : undefined} />
                <span title={world.name} className="min-w-0 truncate font-semibold text-text">
                  {world.name}
                </span>
              </span>
            </th>
            <td className="h-16 border-b border-border/60 px-3 text-text-muted">
              {lastPlayedText(world.lastPlayed, now, navigator.language)}
            </td>
          </motion.tr>
        ))}
      </tbody>
    </table>
  );
}

/**
 * The profile's content under its header, one tab each for worlds, add-ons and resource packs. The tab chosen stays
 * when another profile is selected. The Worlds tab lists `profileId`'s worlds, loaded again when its game ends
 * (`playing` turns false).
 */
export function ContentTabs({ profileId, playing }: { profileId: string; playing: boolean }) {
  const [tab, setTab] = useState<ContentTab>("worlds");
  const indicator = useId();
  const worlds = useWorlds(profileId, playing);
  const icons = useWorldIcons(profileId, worlds.state.status === "ready" ? worlds.state.value : null);
  const worldsPanel = useRef<HTMLDivElement>(null);
  const retryWorlds = () => {
    // Retry goes with the line, so focus waits on the panel for the list.
    worldsPanel.current?.focus();
    worlds.retry();
  };

  const worldsBody =
    worlds.state.status === "loading" ? (
      <WorldsOutline />
    ) : worlds.state.status === "error" ? (
      <WorldsFailed onRetry={retryWorlds} />
    ) : worlds.state.value.length > 0 ? (
      <WorldsTable worlds={worlds.state.value} icons={icons} />
    ) : null;
  // A panel that holds rows or a button is reached through them, so it is not a tab stop of its own.
  const worldsTabStop = worlds.state.status === "loading" || worldsBody === null ? 0 : -1;

  return (
    <Tabs.Root
      value={tab}
      onValueChange={(value) => setTab(value as ContentTab)}
      className="flex flex-1 flex-col gap-4"
    >
      <Tabs.List aria-label="Profile content" className="flex items-center gap-1 border-b border-border pb-3">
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
      {tabs.map(({ value, empty, icon }) =>
        value === "worlds" ? (
          <Tabs.Content
            key={value}
            ref={worldsPanel}
            value={value}
            tabIndex={worldsTabStop}
            className={`flex flex-1 flex-col rounded-md ${focusRing}`}
          >
            {worldsBody ?? <Empty icon={icon}>{empty}</Empty>}
          </Tabs.Content>
        ) : (
          <Tabs.Content key={value} value={value} className={`flex flex-1 flex-col rounded-md ${focusRing}`}>
            <Empty icon={icon}>{empty}</Empty>
          </Tabs.Content>
        ),
      )}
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
