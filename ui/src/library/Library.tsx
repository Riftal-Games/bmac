import { LayoutGroup, motion } from "motion/react";
import { useRef, useState, type ReactNode } from "react";
import { gameView, playingProfile } from "../game/gameView";
import { useGameSession } from "../game/useGameSession";
import { AccountCorner } from "../google/AccountCorner";
import { PlayTermsDialog } from "../google/PlayTerms";
import { hasAccount, useGoogleAccount } from "../google/useGoogleAccount";
import { useGoogleTerms } from "../google/useGoogleTerms";
import { downloadAnnouncement } from "../versions/downloadText";
import { GetTheGame } from "../versions/GetTheGame";
import type { DownloadState } from "../versions/useDownload";
import { useRemoteVersions } from "../versions/useRemoteVersions";
import { mainAction } from "./headerAction";
import { DownloadIcon, SettingsIcon } from "./icons";
import { ease, focusRing } from "./motion";
import { ProfileList, type ProfilesView } from "./ProfileList";
import { ProfilePane, type ActionControl, type VersionControl } from "./ProfilePane";
import { versionFailure } from "./profileText";
import { SettingsPane } from "./SettingsPane";
import { useChooseVersion } from "./useChooseVersion";
import { useInstalledVersions } from "./useInstalledVersions";
import { useLibraryDownload } from "./useLibraryDownload";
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
 * Settings and the account sit in the sidebar's bottom corner. The frame owns the Google account, Play's terms, the
 * one download and the one game, so the corner, the terms dialog, the profile header and Get the game share one of
 * each, and leaving a profile never ends its game.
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
  const download = useLibraryDownload(terms.retry, installed.refetch);
  // Said once per press of the greyed Play, until the download moves on and has something to say.
  const [playNotice, setPlayNotice] = useState<{ reason: string; during: DownloadState } | null>(null);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const headerReview = useRef<HTMLButtonElement>(null);
  // Set when the header's Review terms opens the terms, so focus lands on the main action once they are accepted.
  const reviewedFromHeader = useRef(false);
  const main = useRef<HTMLElement>(null);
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
            downloading: download.state.status === "running" ? download.state.name : null,
          };
  const profile =
    view.status === "ready" ? (view.profiles.find(({ id }) => id === profileId) ?? view.profiles[0] ?? null) : null;
  const selectedProfileId = place === "profile" ? (profile?.id ?? null) : null;

  const installedNames = installed.state.status === "ready" ? installed.state.value : null;
  const savingVersion = profile !== null && chooser.savingId === profile.id;
  // A new version, a changed installed list or a finished download can change whether the shown profile's game can
  // start; a download that only brings launch files leaves the installed list as it was. A chosen version shows
  // before its save lands, and the backend checks the stored profile, so the end of the save checks again and drops
  // any answer from a check started before it.
  const checkKey = [
    profile?.version ?? "",
    installedNames?.join(",") ?? "",
    savingVersion ? "saving" : "",
    download.finishes,
  ].join("|");
  const game = useGameSession(profile?.id ?? null, checkKey);
  const version: VersionControl = {
    choices: versionChoices(installedNames, remote.state.status === "ready" ? remote.state.versions : null),
    loading: remote.state.status === "loading",
    listFailed: remote.state.status === "error",
    onRetryList: remote.retry,
    onChoose: (chosen) => {
      if (profile) chooser.choose(profile.id, chosen);
    },
    saving: savingVersion,
    failure: profile !== null && chooser.failure?.id === profile.id ? versionFailure(chooser.failure.kind) : null,
  };

  const running = download.state.status === "running" ? download.state : null;
  const control: ActionControl = {
    action: mainAction({
      account: account.state,
      terms,
      download: download.state,
      version: profile?.version ?? null,
      installed: installedNames,
      game: profile ? gameView(profile.id, game.session, game.check, checkKey) : { status: "checking" },
    }),
    running: running && profile !== null && running.name === profile.version ? running : null,
    onSignIn: account.signIn,
    onDownload: () => {
      if (profile?.version) download.start(profile.version);
    },
    onCancel: download.cancel,
    onReview: () => {
      reviewedFromHeader.current = true;
      terms.review();
    },
    onRetrySetup: terms.retry,
    onPlay: () => {
      if (profile) game.launch(profile.id);
    },
    onPlayOff: (reason) => setPlayNotice({ reason, during: download.state }),
    onStop: game.stop,
    gameLine: profile !== null && game.notice?.profileId === profile.id ? game.notice.line : null,
    gameCrashed: profile !== null && game.notice?.profileId === profile.id && game.notice.crashed,
    log: profile !== null && game.logOwner === profile.id ? game.log : null,
    refusal: profile !== null && game.refusal?.profileId === profile.id ? game.refusal.id : null,
  };
  const announcement =
    playNotice !== null && playNotice.during === download.state
      ? playNotice.reason
      : downloadAnnouncement(download.state, download.copied);

  const retryProfiles = () => {
    profiles.retry();
    if (installed.state.status === "error") installed.retry();
  };

  // The dialog opens by itself, so it may close over another place. Focus then stays on what is showing rather than
  // going into the hidden Get the game pane, where it would fall to the body.
  const afterTerms = () => {
    if (place === "get-the-game") (reviewButton.current ?? heading.current)?.focus();
    else if (place === "profile" && headerReview.current) headerReview.current.focus();
    else if (place === "profile" && reviewedFromHeader.current)
      main.current?.querySelector<HTMLElement>("[data-main-action]")?.focus();
    else nav.current?.querySelector<HTMLElement>('[aria-current="page"]')?.focus();
    reviewedFromHeader.current = false;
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
            playingId={playingProfile(game.session)}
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
      <main ref={main} className="relative flex min-w-0 flex-1 flex-col overflow-x-hidden overflow-y-auto">
        {place === "profile" && (
          <Pane shown>
            <ProfilePane view={view} profile={profile} version={version} control={control} reviewRef={headerReview} />
          </Pane>
        )}
        {/* Get the game stays mounted while hidden, so going back to it shows its list without fetching it again. */}
        <Pane shown={place === "get-the-game"}>
          <GetTheGame
            account={account.state}
            terms={terms}
            download={download}
            reviewRef={reviewButton}
            headingRef={heading}
          />
        </Pane>
        {place === "settings" && (
          <Pane shown>
            <SettingsPane />
          </Pane>
        )}
        {/* The frame's one live region for downloads, wherever they started. Not a status role: the account corner's
            region is the frame's status. */}
        <p aria-live="polite" aria-atomic="true" data-testid="download-announcer" className="sr-only">
          {announcement}
        </p>
      </main>
      {/* On Get the game, focus goes back to what now stands for the terms: Review terms after Not now, else the
          pane's heading. On a profile it goes to the header's Review terms if it shows one. Elsewhere it goes back to
          the selected sidebar item. */}
      <PlayTermsDialog terms={terms} onClosed={afterTerms} />
    </div>
  );
}
