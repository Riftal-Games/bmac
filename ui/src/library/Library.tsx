import { LayoutGroup, motion } from "motion/react";
import { useRef, useState, type ReactNode } from "react";
import { AccountCorner } from "../google/AccountCorner";
import { PlayTermsDialog } from "../google/PlayTerms";
import { hasAccount, useGoogleAccount } from "../google/useGoogleAccount";
import { useGoogleTerms } from "../google/useGoogleTerms";
import { GetTheGame } from "../versions/GetTheGame";
import { useRemoteVersions } from "../versions/useRemoteVersions";
import { DownloadIcon, SettingsIcon } from "./icons";
import { ease, focusRing } from "./motion";
import { ProfileList, type ProfilesView } from "./ProfileList";
import { ProfilePane, type VersionControl } from "./ProfilePane";
import { versionFailure } from "./profileText";
import { SettingsPane } from "./SettingsPane";
import { useChooseVersion } from "./useChooseVersion";
import { useInstalledVersions } from "./useInstalledVersions";
import { useProfiles } from "./useProfiles";
import { versionChoices } from "./versionChoices";

type Place = "profile" | "get-the-game" | "settings";

function PlaceButton({
  label,
  icon,
  selected,
  onSelect,
}: {
  label: string;
  icon: ReactNode;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <motion.button
      type="button"
      aria-current={selected ? "page" : undefined}
      onClick={onSelect}
      whileTap={{ scale: 0.98 }}
      className={`group relative flex h-(--control-height) shrink-0 items-center gap-3 rounded-sm px-3 text-left text-sm transition-colors duration-(--duration-fast) ease-(--ease-out) ${
        selected ? "font-semibold text-text" : "font-medium text-text-muted hover:bg-surface/50 hover:text-text"
      } ${focusRing}`}
    >
      {selected && (
        <motion.span
          layoutId="library-selection"
          aria-hidden
          transition={{ duration: 0.28, ease }}
          className="absolute inset-0 rounded-sm bg-surface"
        />
      )}
      <span
        className={`relative flex transition-colors duration-(--duration-fast) ease-(--ease-out) ${
          selected ? "text-accent" : "text-text-muted group-hover:text-text"
        }`}
      >
        {icon}
      </span>
      <span className="relative min-w-0 flex-1 truncate">{label}</span>
    </motion.button>
  );
}

function Pane({ shown, children }: { shown: boolean; children: ReactNode }) {
  return (
    <motion.div
      hidden={!shown}
      initial={{ opacity: 0, x: 8 }}
      animate={shown ? { opacity: 1, x: 0 } : { opacity: 0, x: 8 }}
      transition={{ duration: 0.24, ease }}
      className="flex flex-1 flex-col"
    >
      {children}
    </motion.div>
  );
}

/**
 * Concept A's frame (ADR-008): a sidebar with the profiles and places beside a main pane that shows the selected one.
 * Settings and the account sit in the sidebar's bottom corner. The frame owns the Google account and Play's terms,
 * so the corner, the terms dialog and Get the game share one of each.
 */
export function Library() {
  const [place, setPlace] = useState<Place>("profile");
  // Null, or an id no profile has any more, stands for the first profile.
  const [profileId, setProfileId] = useState<string | null>(null);
  const profiles = useProfiles();
  const installed = useInstalledVersions();
  // Loaded with the frame, so the picker's list survives switching places. It never asks for betas or versions that
  // won't run on this Mac (Nasir, 2026-12-18).
  const remote = useRemoteVersions();
  const chooser = useChooseVersion(
    profiles.state.status === "ready" ? profiles.state.value : null,
    profiles.refetch,
  );
  const account = useGoogleAccount();
  const terms = useGoogleTerms(hasAccount(account.state));
  const reviewButton = useRef<HTMLButtonElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const nav = useRef<HTMLElement>(null);

  // The list waits for the installed versions too, so "Not downloaded" never appears a moment after the list.
  // A failed installed list only drops that word.
  const view: ProfilesView =
    profiles.state.status === "error"
      ? { status: "error" }
      : profiles.state.status === "loading" || installed.state.status === "loading"
        ? { status: "loading" }
        : {
            status: "ready",
            profiles: chooser.profiles ?? [],
            installed: installed.state.status === "ready" ? installed.state.value : null,
          };
  const profile =
    view.status === "ready" ? (view.profiles.find(({ id }) => id === profileId) ?? view.profiles[0] ?? null) : null;
  const selectedProfileId = place === "profile" ? (profile?.id ?? null) : null;

  const installedNames = installed.state.status === "ready" ? installed.state.value : null;
  const version: VersionControl = {
    choices: versionChoices(installedNames, remote.state.status === "ready" ? remote.state.versions : null),
    loading: remote.state.status === "loading",
    listFailed: remote.state.status === "error",
    onRetryList: remote.retry,
    onChoose: (chosen) => {
      if (profile) chooser.choose(profile.id, chosen);
    },
    saving: profile !== null && chooser.savingId === profile.id,
    failure: profile !== null && chooser.failure?.id === profile.id ? versionFailure(chooser.failure.kind) : null,
  };

  const retryProfiles = () => {
    profiles.retry();
    if (installed.state.status === "error") installed.retry();
  };

  // The dialog opens by itself, so it may close over another place. Focus then stays on what is showing rather than
  // going into the hidden Get the game pane, where it would fall to the body.
  const afterTerms = () => {
    if (place === "get-the-game") (reviewButton.current ?? heading.current)?.focus();
    else nav.current?.querySelector<HTMLElement>('[aria-current="page"]')?.focus();
  };

  return (
    <div className="flex min-h-0 flex-1">
      <nav
        ref={nav}
        aria-label="Library"
        className="flex w-(--sidebar-width) shrink-0 flex-col gap-1 border-r border-border bg-bg-raised p-3"
      >
        <LayoutGroup id="library-places">
          <ProfileList
            view={view}
            selectedId={selectedProfileId}
            onSelect={(id) => {
              setProfileId(id);
              setPlace("profile");
            }}
            onRetry={retryProfiles}
          />
          <div aria-hidden className="h-2 shrink-0" />
          <PlaceButton
            label="Get the game"
            icon={<DownloadIcon />}
            selected={place === "get-the-game"}
            onSelect={() => setPlace("get-the-game")}
          />
          <div className="flex-1" />
          <PlaceButton
            label="Settings"
            icon={<SettingsIcon />}
            selected={place === "settings"}
            onSelect={() => setPlace("settings")}
          />
        </LayoutGroup>
        <div data-testid="account-slot" className="flex flex-col">
          <div aria-hidden className="my-1 h-px bg-border" />
          <AccountCorner account={account} terms={terms.state} />
        </div>
      </nav>
      <main className="relative flex min-w-0 flex-1 flex-col overflow-x-hidden overflow-y-auto">
        {place === "profile" && (
          <Pane shown>
            <ProfilePane view={view} profile={profile} version={version} />
          </Pane>
        )}
        {/* Get the game stays mounted while hidden, so a running download keeps its progress on screen. */}
        <Pane shown={place === "get-the-game"}>
          <GetTheGame account={account.state} terms={terms} reviewRef={reviewButton} headingRef={heading} />
        </Pane>
        {place === "settings" && (
          <Pane shown>
            <SettingsPane />
          </Pane>
        )}
      </main>
      {/* On Get the game, focus goes back to what now stands for the terms: Review terms after Not now, else the
          pane's heading. Elsewhere it goes back to the selected sidebar item. */}
      <PlayTermsDialog terms={terms} onClosed={afterTerms} />
    </div>
  );
}
