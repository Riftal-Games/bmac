import { motion } from "motion/react";
import { useRef, type ReactNode } from "react";
import type { Profile } from "../ipc/profiles";
import { ease, focusRing } from "./motion";
import { NOT_DOWNLOADED, notDownloaded, VERSIONS_FAILED } from "./profileText";
import type { ProfilesView } from "./ProfileList";
import type { VersionChoices } from "./versionChoices";
import { VersionPicker } from "./VersionPicker";

function Backdrop({ dim }: { dim: boolean }) {
  return (
    <div
      aria-hidden
      className={`pointer-events-none absolute -top-40 left-1/4 h-80 w-[40rem] rounded-full blur-3xl transition-colors duration-(--duration-slow) ease-(--ease-out) ${
        dim ? "bg-surface/40" : "bg-tile/35"
      }`}
    />
  );
}

/** The header's outline with nothing in it: pulsing while the profiles load, still when there is no profile. */
function Outline({ pulse }: { pulse: boolean }) {
  const shade = pulse ? "animate-pulse bg-surface" : "bg-surface/50";
  return (
    <div aria-hidden className="flex h-14 items-center gap-4">
      <span className={`h-8 w-56 rounded-full ${shade}`} />
      <span className="flex-1" />
      <span className={`h-14 w-45 rounded-md ${shade}`} />
    </div>
  );
}

/** What the header needs to offer and save a version. */
export type VersionControl = {
  choices: VersionChoices;
  loading: boolean;
  listFailed: boolean;
  onRetryList: () => void;
  onChoose: (version: string) => void;
  saving: boolean;
  failure: string | null;
};

function Line({ children, action }: { children: string; action?: ReactNode }) {
  return (
    <motion.div
      initial={{ opacity: 0, y: -4 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.22, ease }}
      role="alert"
      className="flex min-h-(--control-height) items-center justify-end gap-3"
    >
      <span className="flex items-center gap-2 text-sm text-danger">
        <span aria-hidden className="size-1.5 shrink-0 rounded-full bg-danger shadow-[var(--glow-danger)]" />
        {children}
      </span>
      {action}
    </motion.div>
  );
}

function Header({
  profile,
  installed,
  version,
}: {
  profile: Profile;
  installed: readonly string[] | null;
  version: VersionControl;
}) {
  const missing = notDownloaded(profile.version, installed);
  const trigger = useRef<HTMLButtonElement>(null);
  return (
    <motion.div
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.26, ease }}
      className="flex flex-col gap-2"
    >
      <header className="flex h-14 min-w-0 items-center gap-4">
        <h1 title={profile.name} className="min-w-0 truncate text-title font-bold tracking-tight">
          {profile.name}
        </h1>
        <span className="flex-1" />
        {missing && (
          <motion.span
            initial={{ opacity: 0, scale: 0.9 }}
            animate={{ opacity: 1, scale: 1 }}
            transition={{ duration: 0.2, ease }}
            className="shrink-0 rounded-full border border-warning/40 bg-warning/10 px-2 py-0.5 text-2xs font-medium whitespace-nowrap text-warning"
          >
            {NOT_DOWNLOADED}
          </motion.span>
        )}
        <div data-testid="profile-version" className="flex shrink-0">
          <VersionPicker
            value={profile.version}
            installed={version.choices.installed}
            available={version.choices.available}
            loading={version.loading}
            onChange={version.onChoose}
            saving={version.saving}
            triggerRef={trigger}
          />
        </div>
      </header>
      {version.failure && <Line>{version.failure}</Line>}
      {version.listFailed && (
        <Line
          action={
            <motion.button
              type="button"
              onClick={() => {
                // The line goes once the list reloads, so focus moves to the picker it serves.
                trigger.current?.focus();
                version.onRetryList();
              }}
              whileTap={{ scale: 0.97 }}
              className={`flex h-(--control-height) shrink-0 items-center rounded-md border border-border px-4 text-sm font-medium text-text transition-colors duration-(--duration-fast) ease-(--ease-out) hover:border-text-faint hover:bg-surface ${focusRing}`}
            >
              Retry
            </motion.button>
          }
        >
          {VERSIONS_FAILED}
        </Line>
      )}
    </motion.div>
  );
}

/** The selected profile's header: its name, and a picker that sets its game version. */
export function ProfilePane({
  view,
  profile,
  version,
}: {
  view: ProfilesView;
  profile: Profile | null;
  version: VersionControl;
}) {
  const ready = view.status === "ready" && profile !== null;
  return (
    <div className="relative flex flex-1 flex-col gap-5 p-8">
      <Backdrop dim={!ready} />
      <div className="relative flex flex-col">
        {view.status === "loading" && (
          <div role="status" aria-label="Loading profile">
            <Outline pulse />
          </div>
        )}
        {view.status === "error" && <Outline pulse={false} />}
        {view.status === "ready" &&
          (profile ? (
            <Header key={profile.id} profile={profile} installed={view.installed} version={version} />
          ) : (
            <Outline pulse={false} />
          ))}
      </div>
    </div>
  );
}
