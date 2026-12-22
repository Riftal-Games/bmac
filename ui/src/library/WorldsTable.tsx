import { motion, useReducedMotion } from "motion/react";
import type { ReactNode } from "react";
import type { World } from "../ipc/content";
import { Tile } from "./contentParts";
import { WorldIcon } from "./icons";
import { ease } from "./motion";
import { lastPlayedText } from "./worldText";

const columnHead = "h-9 border-b border-border px-3 text-left text-xs font-semibold tracking-[0.04em] text-text-muted uppercase";

// The menu button's width and its cell's padding.
const actions = "w-17";

// 16:9 at the height of mockup A1's tile. The tile and the preview share it, so names line up down the column and
// nothing moves when a preview comes.
const thumbnail = "aspect-video h-9 shrink-0 rounded-sm";

/** The table's outline while the worlds load: its header and three rows fading out, in the table's two columns. */
export function WorldsOutline() {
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
        <span className={actions} />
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
            <span className={actions} />
          </span>
        );
      })}
    </div>
  );
}

/**
 * Mockup A1's table, with the two columns there is data for: the world and when it was last played. Each row ends in
 * its menu.
 */
export function WorldsTable({
  worlds,
  icons,
  menu,
}: {
  worlds: World[];
  icons: ReadonlyMap<string, string>;
  menu: (world: World) => ReactNode;
}) {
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
          <td className={`h-9 border-b border-border ${actions}`} />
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
                <Tile
                  shape={thumbnail}
                  testId="world-tile"
                  icon={<WorldIcon size={18} />}
                  picture={world.hasIcon ? icons.get(world.id) : undefined}
                />
                <span title={world.name} className="min-w-0 truncate font-semibold text-text">
                  {world.name}
                </span>
              </span>
            </th>
            <td className="h-16 border-b border-border/60 px-3 text-text-muted">
              {lastPlayedText(world.lastPlayed, now, navigator.language)}
            </td>
            <td className="h-16 border-b border-border/60 px-3">{menu(world)}</td>
          </motion.tr>
        ))}
      </tbody>
    </table>
  );
}
