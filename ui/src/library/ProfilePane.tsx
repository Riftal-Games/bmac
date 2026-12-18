import { motion } from "motion/react";
import type { Profile } from "../ipc/profiles";
import { ease } from "./motion";
import { NO_VERSION, NOT_DOWNLOADED, notDownloaded } from "./profileText";
import type { ProfilesView } from "./ProfileList";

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
      <span className={`h-14 w-44 rounded-md ${shade}`} />
    </div>
  );
}

function Header({ profile, installed }: { profile: Profile; installed: readonly string[] | null }) {
  const missing = notDownloaded(profile.version, installed);
  return (
    <motion.header
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.26, ease }}
      className="flex h-14 min-w-0 items-center gap-4"
    >
      <h1 title={profile.name} className="min-w-0 truncate text-title font-bold tracking-tight">
        {profile.name}
      </h1>
      <span className="flex-1" />
      <p
        data-testid="profile-version"
        className="flex h-14 shrink-0 items-center gap-3 rounded-md bg-surface/60 px-5 ring-1 ring-border/60 ring-inset"
      >
        {profile.version === null ? (
          <span className="text-base font-medium text-text-muted">{NO_VERSION}</span>
        ) : (
          <span className="text-base font-semibold tabular-nums">{profile.version}</span>
        )}
        {missing && (
          <span className="rounded-full border border-warning/40 bg-warning/10 px-2 py-0.5 text-2xs font-medium whitespace-nowrap text-warning">
            {NOT_DOWNLOADED}
          </span>
        )}
      </p>
    </motion.header>
  );
}

/** The selected profile's header: its name and game version. The version picker comes with T-039. */
export function ProfilePane({ view, profile }: { view: ProfilesView; profile: Profile | null }) {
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
            <Header key={profile.id} profile={profile} installed={view.installed} />
          ) : (
            <Outline pulse={false} />
          ))}
      </div>
    </div>
  );
}
