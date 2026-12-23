import { Dialog, DropdownMenu } from "radix-ui";
import { useId, useRef, useState, type FormEvent, type Ref, type RefObject } from "react";
import { Spinner } from "../google/Spinner";
import { profilesDelete, profilesRename, type Profile, type ProfileErrorKind } from "../ipc/profiles";
import { ConfirmDelete } from "./ConfirmDelete";
import { MenuContent, MenuItem, menuTrigger } from "./menu";
import { DuplicateIcon, MoreIcon, PencilIcon, TrashIcon, WindowIcon } from "./icons";
import {
  DELETE,
  deleteQuestion,
  DUPLICATE,
  nameProblem,
  PROFILE_OPTIONS,
  RENAME,
  renameFailure,
  WINDOW_SIZE,
} from "./profileText";
import { FailureLine, NameField, primary, quiet, Sheet } from "./Sheet";

/**
 * The "…" button right of the profile's name, with Rename, Window size, Duplicate and Delete. Duplicate and Delete
 * are off, saying why, when the frame gives a reason. Duplicate keeps the menu open, spinning, until its call ends.
 * The dialogs belong to the frame, which outlives this header.
 */
export function ProfileOptions({
  duplicateOff,
  duplicating,
  deleteOff,
  onRename,
  onWindowSize,
  onDuplicate,
  onDelete,
  triggerRef,
}: {
  /** Why Duplicate is off, or null when it is on. */
  duplicateOff: string | null;
  /** Whether a duplicate runs, of this profile or another. */
  duplicating: boolean;
  /** Why Delete is off, or null when it is on. */
  deleteOff: string | null;
  onRename: () => void;
  onWindowSize: () => void;
  /** Settles when the call ends; null when no call was made. */
  onDuplicate: () => Promise<void> | null;
  onDelete: () => void;
  triggerRef?: Ref<HTMLButtonElement>;
}) {
  // Set when an item opens a dialog, which then holds focus; the menu would otherwise hand it back to the trigger.
  const chose = useRef(false);
  const [open, setOpen] = useState(false);
  const choose = (show: () => void) => () => {
    chose.current = true;
    show();
  };
  return (
    <DropdownMenu.Root open={open} onOpenChange={setOpen}>
      {/* A plain button: motion's tap gesture sends its own pointerdown on Enter, so the menu would toggle twice. */}
      <DropdownMenu.Trigger asChild>
        <button
          ref={triggerRef}
          type="button"
          aria-label={PROFILE_OPTIONS}
          className={menuTrigger}
        >
          <MoreIcon />
        </button>
      </DropdownMenu.Trigger>
      <MenuContent
        align="start"
        onCloseAutoFocus={(event) => {
          if (chose.current) event.preventDefault();
          chose.current = false;
        }}
      >
        <MenuItem icon={<PencilIcon />} label={RENAME} onSelect={choose(onRename)} />
        <MenuItem icon={<WindowIcon />} label={WINDOW_SIZE} onSelect={choose(onWindowSize)} />
        <MenuItem
          icon={<DuplicateIcon />}
          label={DUPLICATE}
          busy={duplicating}
          keepOpen
          disabled={duplicateOff !== null}
          reason={duplicating ? undefined : (duplicateOff ?? undefined)}
          onSelect={() => void onDuplicate()?.then(() => setOpen(false))}
        />
        <MenuItem
          icon={<TrashIcon />}
          label={DELETE}
          tone="danger"
          disabled={deleteOff !== null}
          reason={deleteOff ?? undefined}
          onSelect={choose(onDelete)}
        />
      </MenuContent>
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

  const confirm = () => {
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
    <ConfirmDelete
      question={profile && deleteQuestion(profile.name)}
      deleting={deleting}
      onConfirm={confirm}
      onCancel={onCancel}
      onClosed={onClosed}
    />
  );
}
