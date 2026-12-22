import { motion, useReducedMotion } from "motion/react";
import type { ReactNode } from "react";
import type { Pack } from "../ipc/content";
import { Tile } from "./contentParts";
import { ease } from "./motion";

// Pack icons are square.
const square = "size-9 shrink-0 rounded-sm";

const row = "flex h-16 items-center gap-3 border-b border-border/60 px-3";

/** The list's outline while the packs load: three rows fading out. */
export function PacksOutline({ label }: { label: string }) {
  const reduced = useReducedMotion() ?? false;
  return (
    <div role="status" aria-label={label} className="flex flex-col">
      {[0, 1, 2].map((index) => {
        const delay = { animationDelay: reduced ? undefined : `${index * 120}ms` };
        return (
          <span key={index} aria-hidden className={row} style={{ opacity: 1 - index * 0.25 }}>
            <span className={`${square} animate-pulse bg-surface`} style={delay} />
            <span className="h-3 w-36 animate-pulse rounded-full bg-surface" style={delay} />
            <span className="mr-14 ml-auto h-3 w-10 animate-pulse rounded-full bg-surface/70" style={delay} />
          </span>
        );
      })}
    </div>
  );
}

/** Mockup A3's list: each pack's picture or the tab's `icon`, its name, its version when it has one, and its menu. */
export function PackList({
  packs,
  icons,
  icon,
  menu,
}: {
  packs: Pack[];
  icons: ReadonlyMap<string, string>;
  icon: ReactNode;
  menu: (pack: Pack) => ReactNode;
}) {
  return (
    <ul className="flex flex-col">
      {packs.map((pack, index) => (
        <motion.li
          key={pack.id}
          initial={{ opacity: 0, y: 4 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.22, ease, delay: Math.min(index, 8) * 0.03 }}
          className={`group ${row} transition-colors duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/40`}
        >
          <Tile shape={square} testId="pack-tile" icon={icon} picture={pack.hasIcon ? icons.get(pack.id) : undefined} />
          <span title={pack.name} className="min-w-0 flex-1 truncate text-sm font-semibold text-text">
            {pack.name}
          </span>
          {pack.version !== null && (
            <span title={pack.version} className="max-w-[28%] shrink-0 truncate text-sm text-text-muted tabular-nums">
              {pack.version}
            </span>
          )}
          {menu(pack)}
        </motion.li>
      ))}
    </ul>
  );
}
