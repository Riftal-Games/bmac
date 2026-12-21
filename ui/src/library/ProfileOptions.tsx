import { motion } from "motion/react";
import { AlertDialog, Dialog, DropdownMenu } from "radix-ui";
import { useId, useRef, useState, type FormEvent, type MouseEvent, type ReactNode, type Ref, type RefObject } from "react";
import { Spinner } from "../google/Spinner";
import { profilesDelete, profilesRename, type Profile, type ProfileErrorKind } from "../ipc/profiles";
import { MoreIcon, PencilIcon, TrashIcon } from "./icons";
import { ease, focusRing } from "./motion";
import {
  DELETE,
  deleteQuestion,
  nameProblem,
  PROFILE_OPTIONS,
  RENAME,
  renameFailure,
} from "./profileText";
import { danger, FailureLine, NameField, primary, quiet, Sheet } from "./Sheet";

const item =
  "group flex min-h-(--control-height) cursor-default items-center gap-2.5 rounded-sm px-3 text-sm text-text outline-none transition-colors duration-(--duration-fast) ease-(--ease-out) data-highlighted:bg-surface-strong data-disabled:text-text-muted";

function MenuItem({
  icon,
  label,
  reason,
  tone = "normal",
  disabled = false,
  onSelect,
}: {
  icon: ReactNode;
  label: string;
  /** Why the item is off, shown under its label. */
  reason?: string;
  tone?: "normal" | "danger";
  disabled?: boolean;
  onSelect: () => void;
}) {
  const id = useId();
  return (
    <DropdownMenu.Item
      disabled={disabled}
      onSelect={onSelect}
      aria-labelledby={`${id}-label`}
      aria-describedby={reason ? `${id}-reason` : undefined}
      className={`${item} ${tone === "danger" ? "data-highlighted:text-danger" : ""}`}
    >
      <span
        className={`flex transition-colors duration-(--duration-fast) ease-(--ease-out) ${
          disabled ? "text-text-faint" : "text-text-muted group-data-highlighted:text-current"
        }`}
      >
        {icon}
      </span>
      <span className="flex min-w-0 flex-col py-2">
        <span id={`${id}-label`}>{label}</span>
        {reason && (
          <span id={`${id}-reason`} className="text-xs text-text-faint">
            {reason}
          </span>
        )}
      </span>
    </DropdownMenu.Item>
  );
}

/**
 * The "…" button right of the profile's name, with Rename and Delete. Delete is off, saying why, when the frame
 * gives a reason.
 * The dialogs belong to the frame, which outlives this header.
 */
export function ProfileOptions({
  deleteOff,
  onRename,
  onDelete,
  triggerRef,
}: {
  /** Why Delete is off, or null when it is on. */
  deleteOff: string | null;
  onRename: () => void;
  onDelete: () => void;
  triggerRef?: Ref<HTMLButtonElement>;
}) {
  // Set when an item opens a dialog, which then holds focus; the menu would otherwise hand it back to the trigger.
  const chose = useRef(false);
  const choose = (open: () => void) => () => {
    chose.current = true;
    open();
  };
  return (
    <DropdownMenu.Root>
      {/* A plain button: motion's tap gesture sends its own pointerdown on Enter, so the menu would toggle twice. */}
      <DropdownMenu.Trigger asChild>
        <button
          ref={triggerRef}
          type="button"
          aria-label={PROFILE_OPTIONS}
          className={`flex size-(--control-height) shrink-0 items-center justify-center rounded-sm text-text-muted transition-[background-color,color,scale] duration-(--duration-fast) ease-(--ease-out) hover:bg-surface/60 hover:text-text active:scale-[0.94] data-[state=open]:bg-surface data-[state=open]:text-text ${focusRing}`}
        >
          <MoreIcon />
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          asChild
          align="start"
          sideOffset={6}
          onCloseAutoFocus={(event) => {
            if (chose.current) event.preventDefault();
            chose.current = false;
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: -4, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.18, ease }}
            className="z-30 flex w-60 origin-(--radix-dropdown-menu-content-transform-origin) flex-col gap-0.5 rounded-md border border-border bg-surface p-1.5 shadow-[var(--shadow-popover)]"
          >
            <MenuItem icon={<PencilIcon />} label={RENAME} onSelect={choose(onRename)} />
            <MenuItem
              icon={<TrashIcon />}
              label={DELETE}
              tone="danger"
              disabled={deleteOff !== null}
              reason={deleteOff ?? undefined}
              onSelect={choose(onDelete)}
            />
          </motion.div>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

function RenameForm({
  profile,
  nameRef,
  onBusy,
  onRenamed,
  onUnchanged,
  onGone,
}: {
  profile: Profile;
  nameRef: RefObject<HTMLInputElement | null>;
  onBusy: (busy: boolean) => void;
  onRenamed: (profile: Profile) => void;
  onUnchanged: () => void;
  /** The profile no longer exists, as when another bmac deleted it. */
  onGone: (id: string) => void;
}) {
  const [name, setName] = useState(profile.name);
  const [renaming, setRenaming] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const nameId = useId();
  const reasonId = useId();
  const problem = nameProblem(name);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (problem !== null || renaming) return;
    const next = name.trim();
    if (next === profile.name) {
      onUnchanged();
      return;
    }
    setRenaming(true);
    onBusy(true);
    setFailure(null);
    profilesRename(profile.id, next).then(
      (renamed) => {
        onBusy(false);
        onRenamed(renamed);
      },
      (kind: ProfileErrorKind) => {
        setRenaming(false);
        onBusy(false);
        if (kind === "unknown_profile") onGone(profile.id);
        else setFailure(renameFailure(kind));
      },
    );
  };

  return (
    <form onSubmit={submit} noValidate className="flex flex-col gap-5">
      <NameField
        id={nameId}
        reasonId={reasonId}
        value={name}
        problem={problem}
        readOnly={renaming}
        inputRef={nameRef}
        onChange={setName}
      />
      {failure && <FailureLine>{failure}</FailureLine>}
      <div className="mt-1 flex justify-end gap-2">
        <Dialog.Close className={quiet} disabled={renaming}>
          Cancel
        </Dialog.Close>
        <button
          type="submit"
          aria-disabled={problem !== null || undefined}
          aria-busy={renaming || undefined}
          aria-describedby={problem ? reasonId : undefined}
          className={primary}
        >
          {renaming && <Spinner />}
          {RENAME}
        </button>
      </div>
    </form>
  );
}

/**
 * The Rename sheet: the name field with the New profile sheet's rules, filled with the current name and selected.
 * An unchanged name closes it without a call; a profile already gone closes it too, and the frame drops it.
 */
export function RenameProfileDialog({
  profile,
  onCancel,
  onRenamed,
  onGone,
  onClosed,
}: {
  /** The profile being renamed; the sheet is open while this is set. */
  profile: Profile | null;
  onCancel: () => void;
  onRenamed: (profile: Profile) => void;
  onGone: (id: string) => void;
  onClosed: () => void;
}) {
  const nameRef = useRef<HTMLInputElement>(null);
  const busy = useRef(false);
  return (
    <Sheet
      open={profile !== null}
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
      title="Rename profile"
      busy={busy}
      onOpened={() => {
        nameRef.current?.focus();
        nameRef.current?.select();
      }}
      onClosed={onClosed}
      width="w-96"
    >
      {profile && (
        <RenameForm
          key={profile.id}
          profile={profile}
          nameRef={nameRef}
          onBusy={(next) => {
            busy.current = next;
          }}
          onRenamed={onRenamed}
          onUnchanged={onCancel}
          onGone={onGone}
        />
      )}
    </Sheet>
  );
}

/**
 * The delete confirmation: the question, Cancel and Delete, nothing else. It stays open while the call runs; the
 * frame says how it went.
 */
export function DeleteProfileDialog({
  profile,
  onCancel,
  onDeleted,
  onFailed,
  onClosed,
}: {
  /** The profile to delete; the confirmation is open while this is set. */
  profile: Profile | null;
  onCancel: () => void;
  onDeleted: (id: string) => void;
  onFailed: (id: string, kind: ProfileErrorKind) => void;
  onClosed: () => void;
}) {
  const [deleting, setDeleting] = useState(false);
  const busy = useRef(false);

  const confirm = (event: MouseEvent) => {
    event.preventDefault();
    if (!profile || busy.current) return;
    const { id } = profile;
    busy.current = true;
    setDeleting(true);
    const done = () => {
      busy.current = false;
      setDeleting(false);
    };
    profilesDelete(id).then(
      () => {
        done();
        onDeleted(id);
      },
      (kind: ProfileErrorKind) => {
        done();
        if (kind === "unknown_profile") onDeleted(id);
        else onFailed(id, kind);
      },
    );
  };

  return (
    <AlertDialog.Root
      open={profile !== null}
      onOpenChange={(open) => {
        if (!open && !busy.current) onCancel();
      }}
    >
      <AlertDialog.Portal>
        <AlertDialog.Overlay asChild>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.2 }}
            className="fixed inset-0 z-40 bg-bg/70 backdrop-blur-sm"
          />
        </AlertDialog.Overlay>
        <AlertDialog.Content
          asChild
          aria-describedby={undefined}
          onEscapeKeyDown={(event) => {
            if (busy.current) event.preventDefault();
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            onClosed();
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: 8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.24, ease }}
            className="fixed top-1/2 left-1/2 z-50 flex w-96 max-w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col gap-6 rounded-lg border border-border bg-bg-raised p-6 shadow-[var(--shadow-popover)]"
          >
            <AlertDialog.Title className="text-xl font-semibold tracking-tight break-words">
              {deleteQuestion(profile?.name ?? "")}
            </AlertDialog.Title>
            <div className="flex justify-end gap-2">
              <AlertDialog.Cancel className={quiet} disabled={deleting}>
                Cancel
              </AlertDialog.Cancel>
              <AlertDialog.Action onClick={confirm} aria-busy={deleting || undefined} className={danger}>
                {deleting && <Spinner />}
                {DELETE}
              </AlertDialog.Action>
            </div>
          </motion.div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
