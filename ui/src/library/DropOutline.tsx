import { AnimatePresence, motion } from "motion/react";
import { ImportIcon } from "./icons";
import { DROP_TO_IMPORT } from "./importText";
import { ease } from "./motion";

/** An outline over the pane while files are dragged over the window. It takes no pointer and no space. */
export function DropOutline({ shown }: { shown: boolean }) {
  return (
    <AnimatePresence>
      {shown && (
        <motion.div
          data-testid="drop-outline"
          initial={{ opacity: 0, scale: 0.985 }}
          animate={{ opacity: 1, scale: 1 }}
          exit={{ opacity: 0, scale: 0.985 }}
          transition={{ duration: 0.18, ease }}
          className="pointer-events-none absolute inset-3 z-20 flex items-center justify-center rounded-lg border-2 border-accent bg-bg/80 shadow-[var(--glow-accent)]"
        >
          <p className="flex items-center gap-2.5 rounded-md border border-accent/40 bg-bg-raised px-5 py-3 text-[15px] font-semibold text-text shadow-[var(--shadow-popover)]">
            <span className="flex text-accent">
              <ImportIcon />
            </span>
            {DROP_TO_IMPORT}
          </p>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
