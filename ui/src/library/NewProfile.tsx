import { AnimatePresence, motion } from "motion/react";
import { Dialog } from "radix-ui";
import { useId, useRef, useState, type FormEvent, type RefObject } from "react";
import { Spinner } from "../google/Spinner";
import { profilesCreate, type Profile, type ProfileErrorKind } from "../ipc/profiles";
import { ease, focusRing } from "./motion";
import { createFailure, nameProblem, NOT_DOWNLOADED, notDownloaded, VERSIONS_FAILED } from "./profileText";
import type { VersionChoices } from "./versionChoices";
import { VersionPicker } from "./VersionPicker";

export const CREATE = "Create";
export const CREATE_AND_DOWNLOAD = "Create and download";

/** What the sheet offers as versions, and whether a new download may start now (T-040's rule for Download). */
export type NewProfileVersions = {
  choices: VersionChoices;
  /** The versions on this Mac, or null when that list is unknown, which marks nothing as not downloaded. */
  installed: readonly string[] | null;
  loading: boolean;
  listFailed: boolean;
  onRetryList: () => void;
  canDownload: boolean;
};

const fieldLabel = "text-[13px] font-medium text-text-muted";
const quiet = `flex h-12 shrink-0 items-center justify-center rounded-md border border-border px-4 text-sm font-medium text-text transition-[background-color,border-color,scale] duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-60 ${focusRing}`;
const primary = `flex h-12 shrink-0 items-center justify-center gap-2.5 rounded-md bg-accent px-7 text-[15px] font-semibold whitespace-nowrap text-accent-ink shadow-[var(--glow-accent)] transition-[background-color,color,box-shadow,translate,scale] duration-(--duration-fast) ease-(--ease-out) hover:-translate-y-px hover:bg-accent-strong active:translate-y-0 active:scale-[0.98] aria-busy:cursor-progress aria-disabled:cursor-not-allowed aria-disabled:translate-y-0 aria-disabled:scale-100 aria-disabled:bg-surface aria-disabled:text-text-muted aria-disabled:shadow-none ${focusRing}`;

function Note({ id, tone, children }: { id?: string; tone: "muted" | "danger"; children: string }) {
  return (
    <motion.span
      key={children}
      id={id}
      initial={{ opacity: 0, y: -3 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.18, ease }}
      className={`flex items-center gap-2 text-[13px] ${tone === "danger" ? "text-danger" : "text-text-muted"}`}
    >
      {tone === "danger" && <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger" />}
      {children}
    </motion.span>
  );
}

/**
 * The sheet's fields and buttons. It mounts each time the sheet opens, so every opening starts empty. The version
 * follows the newest installed one, else the newest available, until the player picks one.
 */
function NewProfileForm({
  versions,
  nameRef,
  onBusy,
  onCreated,
}: {
  versions: NewProfileVersions;
  nameRef: RefObject<HTMLInputElement | null>;
  onBusy: (busy: boolean) => void;
  onCreated: (profile: Profile, download: string | null) => void;
}) {
  const [name, setName] = useState("");
  // Set once the name is edited or Create is pressed, so an untouched sheet opens without a complaint.
  const [touched, setTouched] = useState(false);
  const [picked, setPicked] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const nameId = useId();
  const reasonId = useId();
  const versionId = useId();
  const notDownloadedId = useId();

  const { choices, installed } = versions;
  const version = picked ?? choices.installed[0] ?? choices.available[0] ?? null;
  const missing = version !== null && notDownloaded(version, installed);
  const download = missing && versions.canDownload;
  const problem = nameProblem(name);
  const shownProblem = problem !== null && touched ? problem : null;
  const off = problem !== null;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    setTouched(true);
    if (off || creating) return;
    setCreating(true);
    onBusy(true);
    setFailure(null);
    const toDownload = download ? version : null;
    profilesCreate(name.trim(), version).then(
      (profile) => {
        onBusy(false);
        onCreated(profile, toDownload);
      },
      (kind: ProfileErrorKind) => {
        setCreating(false);
        onBusy(false);
        setFailure(createFailure(kind));
      },
    );
  };

  return (
    <form onSubmit={submit} noValidate className="flex flex-col gap-5">
      <div className="flex flex-col gap-1.5">
        <label htmlFor={nameId} className={fieldLabel}>
          Name
        </label>
        <input
          ref={nameRef}
          id={nameId}
          type="text"
          value={name}
          placeholder="Profile name"
          autoComplete="off"
          spellCheck={false}
          readOnly={creating}
          aria-invalid={(shownProblem !== null && name.trim() !== "") || undefined}
          aria-describedby={shownProblem ? reasonId : undefined}
          onChange={(event) => {
            setName(event.target.value);
            setTouched(true);
          }}
          className={`h-12 rounded-md border bg-bg px-3.5 text-[15px] text-text transition-[border-color,background-color] duration-(--duration-fast) ease-(--ease-out) select-text placeholder:text-text-muted hover:border-text-faint focus:border-accent/60 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent ${
            shownProblem !== null && name.trim() !== "" ? "border-danger/60" : "border-border"
          }`}
        />
        <AnimatePresence initial={false}>
          {shownProblem && (
            <Note id={reasonId} tone={name.trim() === "" ? "muted" : "danger"}>
              {shownProblem}
            </Note>
          )}
        </AnimatePresence>
      </div>

      <div role="group" aria-labelledby={versionId} className="flex flex-col gap-1.5">
        <span id={versionId} className={fieldLabel}>
          Version
        </span>
        <VersionPicker
          value={version}
          installed={choices.installed}
          available={choices.available}
          loading={versions.loading}
          onChange={setPicked}
          wide
        />
        <AnimatePresence initial={false}>
          {missing && (
            <Note id={notDownloadedId} tone="muted">
              {NOT_DOWNLOADED}
            </Note>
          )}
        </AnimatePresence>
        {versions.listFailed && (
          <motion.div
            initial={{ opacity: 0, y: -3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.18, ease }}
            className="flex items-center justify-between gap-3"
          >
            <Note tone="danger">{VERSIONS_FAILED}</Note>
            <motion.button
              type="button"
              onClick={versions.onRetryList}
              whileTap={{ scale: 0.97 }}
              className={`flex h-(--control-height) shrink-0 items-center rounded-md border border-border px-4 text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface ${focusRing}`}
            >
              Retry
            </motion.button>
          </motion.div>
        )}
      </div>

      {failure && (
        <motion.p
          key={failure}
          role="alert"
          initial={{ opacity: 0, y: -4 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.22, ease }}
          className="flex items-center gap-2 text-sm text-danger"
        >
          <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger shadow-[var(--glow-danger)]" />
          {failure}
        </motion.p>
      )}

      <div className="mt-1 flex justify-end gap-2">
        <Dialog.Close className={quiet} disabled={creating}>
          Cancel
        </Dialog.Close>
        <button
          type="submit"
          aria-disabled={off || undefined}
          aria-busy={creating || undefined}
          aria-describedby={[shownProblem ? reasonId : null, missing ? notDownloadedId : null].filter(Boolean).join(" ") || undefined}
          className={primary}
        >
          {creating && <Spinner />}
          {download ? CREATE_AND_DOWNLOAD : CREATE}
        </button>
      </div>
    </form>
  );
}

/**
 * The New profile sheet (A4): a name and a game version. Cancel, Escape and a click outside close it without a call;
 * it stays open while the profile is being created. `onCreated` gets the new profile and the version to download
 * with it, if Create was "Create and download".
 */
export function NewProfileDialog({
  open,
  onOpenChange,
  versions,
  onCreated,
  onClosed,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  versions: NewProfileVersions;
  onCreated: (profile: Profile, download: string | null) => void;
  /** Called as the sheet closes, to put focus where it belongs. */
  onClosed: () => void;
}) {
  const nameRef = useRef<HTMLInputElement>(null);
  const busy = useRef(false);
  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (next || !busy.current) onOpenChange(next);
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay asChild>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.2 }}
            className="fixed inset-0 z-40 bg-bg/70 backdrop-blur-sm"
          />
        </Dialog.Overlay>
        <Dialog.Content
          asChild
          aria-describedby={undefined}
          onOpenAutoFocus={(event) => {
            event.preventDefault();
            nameRef.current?.focus();
          }}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            onClosed();
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: 10, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            transition={{ duration: 0.26, ease }}
            className="fixed top-1/2 left-1/2 z-50 flex w-110 max-w-[calc(100vw-2rem)] -translate-x-1/2 -translate-y-1/2 flex-col gap-5 rounded-lg border border-border bg-bg-raised p-6 shadow-[var(--shadow-popover)]"
          >
            <Dialog.Title className="text-xl font-semibold tracking-tight">New profile</Dialog.Title>
            <NewProfileForm
              versions={versions}
              nameRef={nameRef}
              onBusy={(next) => {
                busy.current = next;
              }}
              onCreated={onCreated}
            />
          </motion.div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
