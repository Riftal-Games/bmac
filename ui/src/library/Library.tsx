import { LayoutGroup, motion } from "motion/react";
import { useState, type ReactNode } from "react";
import { GetTheGame } from "../versions/GetTheGame";
import { DownloadIcon, SettingsIcon } from "./icons";
import { ease, focusRing } from "./motion";
import { SettingsPane } from "./SettingsPane";

type Place = "get-the-game" | "settings";

function PlaceButton({
  label,
  icon,
  selected,
  onSelect,
}: {
  label: string;
  icon: ReactNode;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <motion.button
      type="button"
      aria-current={selected ? "page" : undefined}
      onClick={onSelect}
      whileTap={{ scale: 0.98 }}
      className={`group relative flex h-(--control-height) shrink-0 items-center gap-3 rounded-sm px-3 text-left text-sm transition-colors duration-(--duration-fast) ease-(--ease-out) ${
        selected ? "font-semibold text-text" : "font-medium text-text-muted hover:bg-surface/50 hover:text-text"
      } ${focusRing}`}
    >
      {selected && (
        <motion.span
          layoutId="library-selection"
          aria-hidden
          transition={{ duration: 0.28, ease }}
          className="absolute inset-0 rounded-sm bg-surface"
        />
      )}
      <span
        className={`relative flex transition-colors duration-(--duration-fast) ease-(--ease-out) ${
          selected ? "text-accent" : "text-text-muted group-hover:text-text"
        }`}
      >
        {icon}
      </span>
      <span className="relative min-w-0 flex-1 truncate">{label}</span>
    </motion.button>
  );
}

function Pane({ shown, children }: { shown: boolean; children: ReactNode }) {
  return (
    <motion.div
      hidden={!shown}
      initial={{ opacity: 0, x: 8 }}
      animate={shown ? { opacity: 1, x: 0 } : { opacity: 0, x: 8 }}
      transition={{ duration: 0.24, ease }}
      className="flex flex-1 flex-col"
    >
      {children}
    </motion.div>
  );
}

/**
 * Concept A's frame (ADR-008): a sidebar of places beside a main pane that shows the selected one. Settings and the
 * account sit in the sidebar's bottom corner.
 */
export function Library({ account }: { account?: ReactNode }) {
  const [place, setPlace] = useState<Place>("get-the-game");

  return (
    <div className="flex min-h-0 flex-1">
      <nav
        aria-label="Library"
        className="flex w-(--sidebar-width) shrink-0 flex-col gap-1 border-r border-border bg-bg-raised p-3"
      >
        <LayoutGroup id="library-places">
          <PlaceButton
            label="Get the game"
            icon={<DownloadIcon />}
            selected={place === "get-the-game"}
            onSelect={() => setPlace("get-the-game")}
          />
          <div className="flex-1" />
          <PlaceButton
            label="Settings"
            icon={<SettingsIcon />}
            selected={place === "settings"}
            onSelect={() => setPlace("settings")}
          />
        </LayoutGroup>
        <div data-testid="account-slot" className="flex flex-col">
          {account && (
            <>
              <div aria-hidden className="my-1 h-px bg-border" />
              {account}
            </>
          )}
        </div>
      </nav>
      <main className="relative flex min-w-0 flex-1 flex-col overflow-x-hidden overflow-y-auto">
        {/* Get the game stays mounted while hidden, so a running download keeps its progress on screen. */}
        <Pane shown={place === "get-the-game"}>
          <GetTheGame />
        </Pane>
        {place === "settings" && (
          <Pane shown>
            <SettingsPane />
          </Pane>
        )}
      </main>
    </div>
  );
}
