import { motion } from "motion/react";
import { useState, type ReactNode } from "react";
import { ease, focusRing } from "./motion";

export function Empty({ icon, children }: { icon: ReactNode; children: string }) {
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

export function LoadFailed({ children, onRetry }: { children: string; onRetry: () => void }) {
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
        {children}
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

/** An item's picture, faded in once it has loaded. Draws nothing for one that fails to decode. */
function Picture({ src }: { src: string }) {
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

/** A row's tile: `icon`, under the item's picture when it has one. `shape` sets its size and corners. */
export function Tile({
  shape,
  icon,
  picture,
  testId,
}: {
  shape: string;
  icon: ReactNode;
  picture: string | undefined;
  testId: string;
}) {
  return (
    <span
      aria-hidden
      data-testid={testId}
      className={`${shape} relative flex items-center justify-center overflow-hidden bg-tile-deep text-accent/80 transition-colors duration-(--duration-base) ease-(--ease-out) group-hover:bg-tile group-hover:text-accent`}
    >
      {icon}
      {picture !== undefined && <Picture src={picture} />}
    </span>
  );
}
