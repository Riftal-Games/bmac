import { AnimatePresence, motion } from "motion/react";
import { Dialog } from "radix-ui";
import { useId, useRef, useState, type FormEvent, type RefObject } from "react";
import { Spinner } from "../google/Spinner";
import { profilesCreate, type Profile, type ProfileErrorKind } from "../ipc/profiles";
import { ease, focusRing } from "./motion";
import { FailureLine, fieldLabel, NameField, Note, primary, quiet, Sheet } from "./Sheet";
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
      <NameField
        id={nameId}
        reasonId={reasonId}
        value={name}
        problem={shownProblem}
        readOnly={creating}
        inputRef={nameRef}
        onChange={(next) => {
          setName(next);
          setTouched(true);
        }}
      />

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

      {failure && <FailureLine>{failure}</FailureLine>}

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
    <Sheet open={open} onOpenChange={onOpenChange} title="New profile" busy={busy} onOpened={() => nameRef.current?.focus()} onClosed={onClosed}>
      <NewProfileForm
        versions={versions}
        nameRef={nameRef}
        onBusy={(next) => {
          busy.current = next;
        }}
        onCreated={onCreated}
      />
    </Sheet>
  );
}
