import { motion, useReducedMotion } from "motion/react";
import { Select } from "radix-ui";
import type { Ref } from "react";
import { Spinner } from "../google/Spinner";
import { CheckIcon, ChevronIcon, DownloadIcon } from "./icons";
import { ease, focusRing } from "./motion";
import { CHOOSE_VERSION } from "./profileText";

const label = "px-3 pt-2.5 pb-1 text-xs font-semibold tracking-[0.04em] text-text-muted uppercase";

function Option({ version, toDownload }: { version: string; toDownload: boolean }) {
  return (
    <Select.Item
      value={version}
      className="group flex h-(--control-height) shrink-0 cursor-default items-center gap-2 rounded-sm pr-3 pl-2 text-sm text-text outline-none transition-colors duration-(--duration-fast) ease-(--ease-out) select-none data-highlighted:bg-surface-strong data-[state=checked]:font-semibold"
    >
      <span className="flex w-4.5 shrink-0 text-accent">
        <Select.ItemIndicator>
          <CheckIcon />
        </Select.ItemIndicator>
      </span>
      <Select.ItemText>
        <span className="tabular-nums">{version}</span>
      </Select.ItemText>
      {toDownload && (
        <span className="ml-auto flex text-text-faint transition-colors duration-(--duration-fast) ease-(--ease-out) group-data-highlighted:text-text-muted">
          <DownloadIcon size={16} />
        </span>
      )}
    </Select.Item>
  );
}

function LoadingRows() {
  const reduced = useReducedMotion() ?? false;
  return (
    <div role="status" aria-label="Loading versions" className="flex flex-col">
      <span aria-hidden className={`${label} w-fit`}>
        <span className="block h-2.5 w-20 animate-pulse rounded-full bg-surface-strong" />
      </span>
      {[0, 1].map((row) => (
        <span key={row} aria-hidden className="flex h-(--control-height) items-center gap-2 pr-3 pl-2">
          <span className="w-4.5 shrink-0" />
          <span
            className="h-3 w-24 animate-pulse rounded-full bg-surface-strong"
            style={{ animationDelay: reduced ? undefined : `${row * 120}ms`, opacity: 1 - row * 0.3 }}
          />
        </span>
      ))}
    </div>
  );
}

/**
 * A game version picker: installed versions first, then ones to download (ADR-008). It only reports the choice
 * through `onChange`; choosing an available version downloads nothing. `loading` marks the available ones as still
 * coming. `saving` shows a spinner while the caller stores the choice.
 */
export function VersionPicker({
  value,
  installed,
  available,
  loading,
  onChange,
  saving = false,
  wide = false,
  triggerRef,
}: {
  value: string | null;
  installed: readonly string[];
  available: readonly string[];
  loading: boolean;
  onChange: (version: string) => void;
  saving?: boolean;
  /** Fills its field's width at a form field's height, as in the New profile sheet, instead of the header's size. */
  wide?: boolean;
  triggerRef?: Ref<HTMLButtonElement>;
}) {
  const empty = installed.length === 0 && available.length === 0 && !loading;
  return (
    <Select.Root value={value ?? ""} onValueChange={onChange}>
      <Select.Trigger
        ref={triggerRef}
        aria-label={value === null ? CHOOSE_VERSION : `Version ${value}`}
        aria-busy={saving || undefined}
        className={`group flex ${wide ? "h-12 w-full" : "h-14 max-w-60 min-w-45"} shrink-0 items-center justify-between gap-3 rounded-md border border-border bg-surface pr-4 pl-5 text-base font-semibold text-text transition-[background-color,border-color,scale] duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface-strong active:scale-[0.98] data-placeholder:font-medium data-placeholder:text-text-muted data-[state=open]:border-accent/50 data-[state=open]:bg-surface-strong ${focusRing}`}
      >
        <span className="min-w-0 truncate tabular-nums">
          <Select.Value placeholder={CHOOSE_VERSION}>{value}</Select.Value>
        </span>
        <span className="flex text-text-muted">
          {saving ? (
            <Spinner />
          ) : (
            <span className="flex transition-transform duration-(--duration-base) ease-(--ease-out) group-data-[state=open]:rotate-180">
              <ChevronIcon />
            </span>
          )}
        </span>
      </Select.Trigger>
      <Select.Portal>
        <Select.Content position="popper" side="bottom" align="end" sideOffset={8} className="z-30">
          <motion.div
            initial={{ opacity: 0, y: -4, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.18, ease }}
            className="flex w-75 origin-(--radix-select-content-transform-origin) flex-col rounded-lg border border-border bg-surface p-2 shadow-[var(--shadow-popover)]"
          >
            <Select.Viewport className="flex max-h-[min(24rem,calc(var(--radix-select-content-available-height)-1rem))] flex-col">
              {installed.length > 0 && (
                <Select.Group className="flex flex-col">
                  <Select.Label className={label}>Installed</Select.Label>
                  {installed.map((version) => (
                    <Option key={version} version={version} toDownload={false} />
                  ))}
                </Select.Group>
              )}
              {available.length > 0 && (
                <Select.Group className="flex flex-col">
                  <Select.Label className={label}>Available</Select.Label>
                  {available.map((version) => (
                    <Option key={version} version={version} toDownload />
                  ))}
                </Select.Group>
              )}
              {loading && available.length === 0 && <LoadingRows />}
              {empty && <p className="px-3 py-3 text-sm text-text-muted">No versions</p>}
            </Select.Viewport>
          </motion.div>
        </Select.Content>
      </Select.Portal>
    </Select.Root>
  );
}
