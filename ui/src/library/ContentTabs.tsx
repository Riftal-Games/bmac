import { motion } from "motion/react";
import { Tabs } from "radix-ui";
import { useId, useState, type ReactNode } from "react";
import { AddOnIcon, ResourcePackIcon, WorldIcon } from "./icons";
import { ease, focusRing } from "./motion";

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

/**
 * The profile's content under its header, one tab each for worlds, add-ons and resource packs. The tab chosen stays
 * when another profile is selected.
 */
export function ContentTabs() {
  const [tab, setTab] = useState<ContentTab>("worlds");
  const indicator = useId();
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
      {tabs.map(({ value, empty, icon }) => (
        <Tabs.Content key={value} value={value} className={`flex flex-1 flex-col rounded-md ${focusRing}`}>
          <Empty icon={icon}>{empty}</Empty>
        </Tabs.Content>
      ))}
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
