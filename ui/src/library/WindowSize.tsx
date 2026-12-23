import { Dialog, RadioGroup } from "radix-ui";
import { useId, useRef, useState, type FormEvent, type KeyboardEvent, type RefObject } from "react";
import { Spinner } from "../google/Spinner";
import { profilesSetWindow, type Profile, type ProfileErrorKind, type WindowSize } from "../ipc/profiles";
import { focusRing } from "./motion";
import { DEFAULT_SIZE, SAVE, sizeLabel, WINDOW_SIZE, windowFailure } from "./profileText";
import { FailureLine, primary, quiet, Sheet } from "./Sheet";
import { DEFAULT_WINDOW, sameSize, windowSizes } from "./windowSizes";

function Choice({ size, onEnter }: { size: WindowSize; onEnter: (event: KeyboardEvent) => void }) {
  const id = useId();
  const isDefault = sameSize(size, DEFAULT_WINDOW);
  return (
    <RadioGroup.Item
      value={sizeLabel(size)}
      aria-labelledby={`${id}-size`}
      aria-describedby={isDefault ? `${id}-default` : undefined}
      onKeyDown={onEnter}
      className={`group flex h-12 shrink-0 items-center gap-3 rounded-md border border-border px-3.5 text-left text-[15px] text-text transition-[background-color,border-color,scale] duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface active:scale-[0.98] data-[state=checked]:border-accent/60 data-[state=checked]:bg-surface data-[state=checked]:font-semibold ${focusRing}`}
    >
      <span
        aria-hidden
        className="flex size-4.5 shrink-0 items-center justify-center rounded-full border border-text-faint transition-colors duration-(--duration-fast) ease-(--ease-out) group-data-[state=checked]:border-accent"
      >
        <span className="size-2.5 scale-0 rounded-full bg-accent transition-[scale] duration-(--duration-base) ease-(--ease-out) group-data-[state=checked]:scale-100" />
      </span>
      <span id={`${id}-size`} className="tabular-nums">
        {sizeLabel(size)}
      </span>
      {isDefault && (
        <span id={`${id}-default`} className="ml-auto text-xs font-medium text-text-muted">
          {DEFAULT_SIZE}
        </span>
      )}
    </RadioGroup.Item>
  );
}

function WindowForm({
  profile,
  groupRef,
  onBusy,
  onSaved,
  onUnchanged,
  onGone,
}: {
  profile: Profile;
  groupRef: RefObject<HTMLDivElement | null>;
  onBusy: (busy: boolean) => void;
  onSaved: (profile: Profile) => void;
  onUnchanged: () => void;
  onGone: (id: string) => void;
}) {
  // Read as the sheet opens, so it is the screen the app is on now. A webview's screen is measured in points.
  const [area] = useState<WindowSize>(() => ({ width: window.screen.availWidth, height: window.screen.availHeight }));
  const saved = profile.window ?? DEFAULT_WINDOW;
  const sizes = windowSizes(area, profile.window);
  const [picked, setPicked] = useState(saved);
  const [saving, setSaving] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    if (sameSize(picked, saved)) {
      onUnchanged();
      return;
    }
    setSaving(true);
    onBusy(true);
    setFailure(null);
    profilesSetWindow(profile.id, sameSize(picked, DEFAULT_WINDOW) ? null : picked).then(
      (changed) => {
        onBusy(false);
        onSaved(changed);
      },
      (kind: ProfileErrorKind) => {
        setSaving(false);
        onBusy(false);
        if (kind === "unknown_profile") onGone(profile.id);
        else setFailure(windowFailure(kind));
      },
    );
  };

  // A radio takes Enter for itself, so it submits the sheet by hand, as Enter in the other sheets' fields does.
  const onEnter = (event: KeyboardEvent) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    event.currentTarget.closest("form")?.requestSubmit();
  };

  return (
    <form onSubmit={submit} className="flex flex-col gap-5">
      <RadioGroup.Root
        ref={groupRef}
        aria-label={WINDOW_SIZE}
        value={sizeLabel(picked)}
        onValueChange={(value) => {
          const next = sizes.find((size) => sizeLabel(size) === value);
          if (next && !saving) setPicked(next);
        }}
        className="flex flex-col gap-2"
      >
        {sizes.map((size) => (
          <Choice key={sizeLabel(size)} size={size} onEnter={onEnter} />
        ))}
      </RadioGroup.Root>
      {failure && <FailureLine>{failure}</FailureLine>}
      <div className="mt-1 flex justify-end gap-2">
        <Dialog.Close className={quiet} disabled={saving}>
          Cancel
        </Dialog.Close>
        <button type="submit" aria-busy={saving || undefined} className={primary}>
          {saving && <Spinner />}
          {SAVE}
        </button>
      </div>
    </form>
  );
}

/**
 * The Window size sheet: the size the profile's game opens at. An unchanged size closes it without a call; a profile
 * already gone closes it too, and the frame drops it.
 */
export function WindowSizeDialog({
  profile,
  onCancel,
  onSaved,
  onGone,
  onClosed,
}: {
  /** The profile being set; the sheet is open while this is set. */
  profile: Profile | null;
  onCancel: () => void;
  onSaved: (profile: Profile) => void;
  onGone: (id: string) => void;
  onClosed: () => void;
}) {
  const groupRef = useRef<HTMLDivElement>(null);
  const busy = useRef(false);
  return (
    <Sheet
      open={profile !== null}
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title={WINDOW_SIZE}
      busy={busy}
      onOpened={() => groupRef.current?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus()}
      onClosed={onClosed}
      width="w-96"
    >
      {profile && (
        <WindowForm
          key={profile.id}
          profile={profile}
          groupRef={groupRef}
          onBusy={(next) => {
            busy.current = next;
          }}
          onSaved={onSaved}
          onUnchanged={onCancel}
          onGone={onGone}
        />
      )}
    </Sheet>
  );
}
