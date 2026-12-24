import { LayoutGroup, motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type Ref } from "react";
import { gameView, playingProfile, type GameCheck } from "../game/gameView";
import { useGameSession } from "../game/useGameSession";
import { AccountCorner } from "../google/AccountCorner";
import { PlayTermsDialog } from "../google/PlayTerms";
import { hasAccount, useGoogleAccount } from "../google/useGoogleAccount";
import { useGoogleTerms } from "../google/useGoogleTerms";
import { profilesDuplicate, type Profile, type ProfileErrorKind } from "../ipc/profiles";
import { downloadBlock, WAIT_FOR_DELETE, type Block } from "../versions/downloadBlock";
import { downloadAnnouncement } from "../versions/downloadText";
import type { DownloadState } from "../versions/useDownload";
import { useRemoteVersions } from "../versions/useRemoteVersions";
import { DropOutline } from "./DropOutline";
import { mainAction } from "./headerAction";
import { PlusIcon, SettingsIcon } from "./icons";
import { ease, focusRing } from "./motion";
import { NewProfileDialog } from "./NewProfile";
import { ProfileList, type ProfilesView } from "./ProfileList";
import { DeleteProfileDialog, RenameProfileDialog } from "./ProfileOptions";
import { ProfilePane, type ActionControl, type OptionsControl, type VersionControl } from "./ProfilePane";
import {
  deleteFailure,
  deleteLeftover,
  duplicateFailure,
  KEEP_ONE_PROFILE,
  STOP_GAME_FIRST,
  versionFailure,
  WAIT_FOR_DUPLICATE,
} from "./profileText";
import { SettingsPane } from "./SettingsPane";
import { useChooseVersion } from "./useChooseVersion";
import { useDeleteContent } from "./useDeleteContent";
import { useDeleteProfile } from "./useDeleteProfile";
import { useDeleteVersion } from "./useDeleteVersion";
import { useFileDrop } from "./useFileDrop";
import { useImport } from "./useImport";
import { useImportVersion } from "./useImportVersion";
import { useInstalledVersions } from "./useInstalledVersions";
import { useLibraryDownload } from "./useLibraryDownload";
import { modalOpen, useModalOpen } from "./useModalOpen";
import { useProfiles } from "./useProfiles";
import { scrollContent, useScrollCues } from "./useScrollCues";
import { versionChoices } from "./versionChoices";
import { deletedVersion, importBlock, importedVersion, WAIT_FOR_DOWNLOAD, WAIT_FOR_IMPORT } from "./versionText";
import { WindowSizeDialog } from "./WindowSize";

type Place = "profile" | "settings";

// Why the other downloads, deletes and imports of a version wait for the one that runs.
const versionWaits = { download: WAIT_FOR_DOWNLOAD, delete: WAIT_FOR_DELETE, import: WAIT_FOR_IMPORT };

type Change = { kind: "created" | "renamed" | "resized"; profile: Profile } | { kind: "deleted"; id: string };
// A change made here, drawn over the list it was made on until the list read after it lands, which holds it.
type Edit = { base: Profile[] | null } & Change;

function withEdits(list: Profile[], edits: Edit[]): Profile[] {
  return edits.reduce((drawn, edit) => {
    switch (edit.kind) {
      case "created":
        return drawn.some(({ id }) => id === edit.profile.id) ? drawn : [...drawn, edit.profile];
      case "renamed":
        return drawn.map((profile) =>
          profile.id === edit.profile.id ? { ...profile, name: edit.profile.name } : profile,
        );
      case "resized":
        return drawn.map((profile) =>
          profile.id === edit.profile.id ? { ...profile, window: edit.profile.window } : profile,
        );
      case "deleted":
        return drawn.filter(({ id }) => id !== edit.id);
    }
  }, list);
}

function PlaceButton({
  label,
  icon,
  selected,
  onSelect,
  buttonRef,
}: {
  label: string;
  icon: ReactNode;
  selected: boolean;
  onSelect: () => void;
  buttonRef?: Ref<HTMLButtonElement>;
}) {
  return (
    <motion.button
      ref={buttonRef}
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

function Pane({ children }: { children: ReactNode }) {
  return (
    <motion.div
      initial={{ opacity: 0, x: 8 }}
      animate={{ opacity: 1, x: 0 }}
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
 * one download and the one game, so the corner, the terms dialog and every profile header share one of each, and
 * leaving a profile never ends its download or its game. Downloads start only from a profile's header.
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
  // Held by the frame, so a delete goes on, and stays the only one, while Settings is away.
  const afterVersionDelete = (name: string) => {
    download.forget(name);
    setPlayNotice((notice) => (notice?.reason === WAIT_FOR_DELETE ? null : notice));
  };
  const versionDeletion = useDeleteVersion(
    installed.state,
    installed.refetch,
    afterVersionDelete,
    place === "settings",
    download.state.status === "finished" ? download.state.name : null,
  );
  const deletingVersion = versionDeletion.running !== null;
  // Set when Settings asks for the terms, by its own step or an APK import, so focus stays there as they close.
  const [termsFromSettings, setTermsFromSettings] = useState(false);
  const readTermsAfterImport = () => {
    setTermsFromSettings(true);
    terms.retry();
  };
  const playAccess = {
    signedOut: account.state.status === "signed_out" || account.state.status === "signing_in",
    open: account.state.status === "signed_in" && terms.ready,
  };
  const inSettings = place === "settings";
  const versionImport = useImportVersion(installed.state, installed.refetch, inSettings, readTermsAfterImport, playAccess);
  // The backend runs one download, delete or import of a version at a time and refuses the others as busy.
  const versionWork =
    download.state.status === "running"
      ? "download"
      : deletingVersion
        ? "delete"
        : versionImport.running
          ? "import"
          : null;
  const headerReview = useRef<HTMLButtonElement>(null);
  // Set when the header's Review terms opens the terms, so focus lands on the main action once they are accepted.
  const reviewedFromHeader = useRef(false);
  const settingsReview = useRef<HTMLButtonElement>(null);
  const main = useRef<HTMLElement>(null);
  const nav = useRef<HTMLElement>(null);
  const [creating, setCreating] = useState(false);
  const newProfileButton = useRef<HTMLButtonElement>(null);
  // Whether the sheet last closed on a new profile, which then takes focus rather than the New profile button.
  const justCreated = useRef(false);
  const [edits, setEdits] = useState<Edit[]>([]);
  const listed = profiles.state.status === "ready" ? profiles.state.value : null;
  // A call's answer can land after a list read that started during it, so a change is drawn over the list on screen
  // when it lands, not the one it was asked from.
  const latestListed = useRef(listed);
  useLayoutEffect(() => {
    latestListed.current = listed;
  }, [listed]);
  const edit = (change: Change) => {
    const base = latestListed.current;
    setEdits((current) => [...current.filter((held) => held.base === base), { base, ...change }]);
    profiles.refetch();
  };
  const [renaming, setRenaming] = useState<Profile | null>(null);
  const [resizing, setResizing] = useState<Profile | null>(null);
  // The one line under a profile's header for a duplicate or delete of it that failed.
  // `refusedOn` marks a refusal for a running game: it is the game check from before, which the line outlasts.
  const [optionFailure, setOptionFailure] = useState<{ id: string; line: string; refusedOn?: GameCheck } | null>(null);
  // Counts the duplicates and profile deletes refused for a running game, each of which checks the game again.
  const [refusedOptions, setRefusedOptions] = useState(0);
  // The profile a running duplicate copies.
  const [copyingId, setCopyingId] = useState<string | null>(null);
  // A ref as well: two presses can land before the next render.
  const copying = useRef(false);
  // Where focus goes once a duplicate's answer is drawn.
  const focusAfterCopy = useRef<"options" | "nav" | null>(null);
  const optionsButton = useRef<HTMLButtonElement>(null);
  // Whether a sheet last closed on a profile that left the list, so focus goes to the profile selected in its place.
  const justRemoved = useRef(false);

  // Set while the installed list loads again for Settings' Retry, which the sidebar sits out as it is.
  const [retriedInSettings, setRetriedInSettings] = useState(false);

  // The list waits for the installed versions too, so "Not downloaded" never appears a moment after the list.
  // A failed installed list only drops that word.
  const view: ProfilesView =
    profiles.state.status === "error"
      ? { status: "error" }
      : profiles.state.status === "loading" || (installed.state.status === "loading" && !retriedInSettings)
        ? { status: "loading" }
        : {
            status: "ready",
            profiles: withEdits(chooser.profiles ?? [], edits.filter(({ base }) => base === listed)),
            installed: installed.state.status === "ready" ? installed.state.value : null,
            downloading: download.state.status === "running" ? download.state.name : null,
          };
  const profile =
    view.status === "ready" ? (view.profiles.find(({ id }) => id === profileId) ?? view.profiles[0] ?? null) : null;
  const selectedProfileId = place === "profile" ? (profile?.id ?? null) : null;
  // A duplicate answers seconds after it was asked, so it reads what is shown then.
  const shownNow = useRef(selectedProfileId);
  useLayoutEffect(() => {
    shownNow.current = selectedProfileId;
  }, [selectedProfileId]);
  useEffect(() => {
    const target = focusAfterCopy.current;
    if (target === null) return;
    focusAfterCopy.current = null;
    if (target === "options") optionsButton.current?.focus();
    else nav.current?.querySelector<HTMLElement>('[aria-current="page"]')?.focus();
  });

  // Settings and each profile's page share one scrolling box, and each opens at its top. Declared before the box's cues,
  // so that they look at it there.
  const page = place === "settings" ? place : (profile?.id ?? null);
  useLayoutEffect(() => {
    if (main.current) main.current.scrollTop = 0;
  }, [page]);
  // A page ends in 32 px of padding, of which the last 4 can hold a focus ring.
  const paneScroll = useScrollCues(main, { top: "top-0", bottom: "bottom-0", from: "from-bg", end: 28 });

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
    refusedOptions,
    versionDeletion.refusals,
  ].join("|");
  const game = useGameSession(profile?.id ?? null, checkKey);
  const latestCheck = useRef(game.check);
  useLayoutEffect(() => {
    latestCheck.current = game.check;
  }, [game.check]);
  // A newer check that finds no game ends a line saying to stop one.
  const noGameSince = (refusedOn: GameCheck) =>
    game.session.status === "idle" &&
    game.check !== refusedOn &&
    game.check.status === "ready" &&
    game.check.state.state !== "playing";
  if (optionFailure?.refusedOn !== undefined && noGameSince(optionFailure.refusedOn)) setOptionFailure(null);
  const versionRefusedOn = versionDeletion.failure?.refusedOn ?? null;
  if (versionRefusedOn !== null && noGameSince(versionRefusedOn)) versionDeletion.clearOutcome();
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
  const playingId = playingProfile(game.session);
  const playing = profile !== null && playingId === profile.id;
  // Held by the frame, so an import stays the only one while the pane is away.
  const imports = useImport(profile?.id ?? null, playingId);
  const deletions = useDeleteContent(
    profile?.id ?? null,
    game.session.status === "idle" ? null : game.session.profileId,
  );
  // A drop imports where the Import button is on screen and can be used: never behind a modal, though an open menu
  // is no bar. While this profile's game runs it only says to stop the game, so no outline offers an import.
  const takesDrop = selectedProfileId !== null && !imports.busy && !deletions.running;
  const underModal = useModalOpen();
  const filesOver = useFileDrop(() => {
    // Asked of the page itself, which can be ahead of the last render.
    if (takesDrop && !modalOpen()) imports.startDropped();
  });
  const action = mainAction({
    account: account.state,
    terms,
    download: download.state,
    version: profile?.version ?? null,
    installed: installedNames,
    game: profile ? gameView(profile.id, game.session, game.check, checkKey) : { status: "checking" },
    deleting: deletingVersion,
    importing: versionImport.running,
  });
  // The backend would start a game only after a duplicate or a version delete ends.
  const playWaits = copyingId !== null ? WAIT_FOR_DUPLICATE : deletingVersion ? WAIT_FOR_DELETE : null;
  const control: ActionControl = {
    action:
      playWaits !== null && action.kind === "play" && action.state === "on"
        ? { kind: "play", state: "off", reason: playWaits }
        : action,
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
      : downloadAnnouncement(download.state);

  const retryProfiles = () => {
    profiles.retry();
    if (installed.state.status === "error") {
      setRetriedInSettings(false);
      installed.retry();
    }
  };

  const onCreated = (made: Profile, toDownload: string | null) => {
    edit({ kind: "created", profile: made });
    setProfileId(made.id);
    setPlace("profile");
    justCreated.current = true;
    setCreating(false);
    // The header's own path, so the new profile's header shows the download card.
    if (toDownload !== null) download.start(toDownload);
  };

  const afterNewProfile = () => {
    if (justCreated.current) nav.current?.querySelector<HTMLElement>('[aria-current="page"]')?.focus();
    else newProfileButton.current?.focus();
    justCreated.current = false;
  };

  // The copy takes the selection only from a player still on its source with no sheet open; otherwise it just
  // joins the list.
  const duplicate = (id: string) => {
    if (copying.current) return null;
    copying.current = true;
    setCopyingId(id);
    setOptionFailure(null);
    const stillThere = () => shownNow.current === id && !modalOpen();
    const done = () => {
      copying.current = false;
      setCopyingId(null);
      setPlayNotice((notice) => (notice?.reason === WAIT_FOR_DUPLICATE ? null : notice));
    };
    return profilesDuplicate(id).then(
      (copy) => {
        done();
        edit({ kind: "created", profile: copy });
        if (!stillThere()) return;
        setProfileId(copy.id);
        focusAfterCopy.current = "options";
      },
      (kind: ProfileErrorKind) => {
        done();
        if (kind === "playing") {
          setOptionFailure({ id, line: duplicateFailure(kind), refusedOn: latestCheck.current });
          setRefusedOptions((count) => count + 1);
          return;
        }
        if (kind !== "unknown_profile") {
          setOptionFailure({ id, line: duplicateFailure(kind) });
          return;
        }
        edit({ kind: "deleted", id });
        if (!stillThere()) return;
        setProfileId(null);
        focusAfterCopy.current = "nav";
      },
    );
  };

  // A deleted profile, or one found gone, leaves the list; null selects the first profile left.
  const removed = (id: string) => {
    edit({ kind: "deleted", id });
    setProfileId(null);
    setPlace("profile");
    justRemoved.current = true;
    setRenaming(null);
    setResizing(null);
  };

  // `left` is the list read after the failure, or null when it couldn't be read.
  const deleteFailed = ({ id, name }: Profile, kind: ProfileErrorKind, left: Profile[] | null) => {
    const first = left?.[0];
    if (first !== undefined && !left?.some((each) => each.id === id)) {
      removed(id);
      setOptionFailure({ id: first.id, line: deleteLeftover(name) });
    } else if (kind === "playing") {
      setOptionFailure({ id, line: deleteFailure(kind), refusedOn: latestCheck.current });
      setRefusedOptions((count) => count + 1);
    } else {
      setOptionFailure({ id, line: deleteFailure(kind) });
    }
  };
  // Held by the frame with the other work that can be running.
  const profileDeletion = useDeleteProfile(
    view.status === "ready" ? view.profiles : null,
    profiles.refetch,
    removed,
    deleteFailed,
  );
  // The profile the last delete confirmation was for.
  const askedToDelete = useRef<string | null>(null);
  // Whether that delete was sent, so the list read after it can still fail.
  const deleteSent = useRef(false);
  const profilesRetry = () => nav.current?.querySelector<HTMLElement>('[role="group"] [role="alert"] button');
  // A failed read takes the focused button away with the list.
  useEffect(() => {
    if (view.status !== "error" || !deleteSent.current) return;
    if (document.activeElement === null || document.activeElement === document.body) profilesRetry()?.focus();
  }, [view.status]);

  const options: OptionsControl = {
    // The backend refuses a duplicate while any profile's game runs.
    duplicateOff: game.session.status === "idle" ? null : STOP_GAME_FIRST,
    duplicating: copyingId !== null,
    onDuplicate: () => (profile ? duplicate(profile.id) : null),
    deleteOff:
      view.status !== "ready" || view.profiles.length <= 1
        ? KEEP_ONE_PROFILE
        : // The backend removes no profile's data while any game runs.
          game.session.status !== "idle"
          ? STOP_GAME_FIRST
          : profile !== null && copyingId === profile.id
            ? WAIT_FOR_DUPLICATE
            : null,
    onRename: () => {
      setOptionFailure(null);
      setRenaming(profile);
    },
    onWindowSize: () => {
      setOptionFailure(null);
      setResizing(profile);
    },
    onDelete: () => {
      setOptionFailure(null);
      if (profile === null) return;
      askedToDelete.current = profile.id;
      deleteSent.current = false;
      profileDeletion.ask(profile);
    },
    failure: profile !== null && optionFailure?.id === profile.id ? optionFailure.line : null,
    triggerRef: optionsButton,
  };

  const onRenamed = (renamed: Profile) => {
    edit({ kind: "renamed", profile: renamed });
    setRenaming(null);
  };

  const onResized = (resized: Profile) => {
    edit({ kind: "resized", profile: resized });
    setResizing(null);
  };

  const afterOptions = () => {
    if (justRemoved.current) nav.current?.querySelector<HTMLElement>('[aria-current="page"]')?.focus();
    else optionsButton.current?.focus();
    justRemoved.current = false;
  };

  const afterDelete = () => {
    const retry = profilesRetry();
    if (retry) {
      justRemoved.current = false;
      retry.focus();
      return;
    }
    // The confirmation also closes by itself when its profile goes.
    if (!latestListed.current?.some(({ id }) => id === askedToDelete.current)) justRemoved.current = true;
    afterOptions();
  };

  const playBlock = downloadBlock(account.state, terms, download.state, deletingVersion);
  const importPlayBlock = importBlock(playBlock, account.state.status);
  // Google Play's step for Settings, which picks when it shows: one there is to take, or after an import it shut out,
  // any reason still left.
  const settingsPlayBlock =
    importPlayBlock !== null && !importPlayBlock.waiting && (importPlayBlock.action !== null || versionImport.blocked)
      ? importPlayBlock
      : null;

  // The line as it was when its Retry was pressed, kept until Google Play answers: taking it away at once would move
  // the list up, and a Delete under the pointer.
  const [retried, setRetried] = useState<Block | null>(null);
  if (retried !== null && terms.state.status !== "checking") setRetried(null);
  // A pressed Retry's ending is held until Settings has shown it and is left, as a failed import's line is.
  const [retryNews, setRetryNews] = useState<"unseen" | "seen" | null>(null);
  const [wasInSettings, setWasInSettings] = useState(inSettings);
  if (wasInSettings !== inSettings) {
    setWasInSettings(inSettings);
    if (!inSettings && retryNews === "seen") setRetryNews(null);
  }
  const retryMoot = retried === null && (terms.ready || account.state.status !== "signed_in");
  if (retryNews !== null && retryMoot) setRetryNews(null);

  // The dialog opens by itself, so it may close over another place. Focus then stays on what is showing.
  const afterTerms = () => {
    if (place === "profile" && headerReview.current) headerReview.current.focus();
    else if (place === "profile" && reviewedFromHeader.current)
      main.current?.querySelector<HTMLElement>("[data-main-action]")?.focus();
    else if (place === "settings" && termsFromSettings)
      (settingsReview.current ?? main.current?.querySelector<HTMLElement>("[data-import-menu]"))?.focus();
    else nav.current?.querySelector<HTMLElement>('[aria-current="page"]')?.focus();
    reviewedFromHeader.current = false;
    setTermsFromSettings(false);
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
            playingId={playingId}
            onSelect={(id) => {
              setProfileId(id);
              setPlace("profile");
            }}
            onRetry={retryProfiles}
          />
          <PlaceButton
            label="New profile"
            icon={<PlusIcon />}
            selected={false}
            onSelect={() => setCreating(true)}
            buttonRef={newProfileButton}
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
      {/* Holds the outline still over the part of the pane on screen, however far the pane is scrolled. */}
      <div className="relative flex min-w-0 flex-1 flex-col">
        {/* The scroll padding keeps a row scrolled to, and its focus ring, clear of the edges and their cues. */}
        <main
          ref={main}
          onScroll={paneScroll.onScroll}
          onFocus={paneScroll.onFocus}
          className="relative flex min-w-0 flex-1 scroll-py-5 flex-col overflow-x-hidden overflow-y-auto"
        >
          <div className={`${scrollContent} grow`}>
            {place === "profile" && (
              <Pane>
                <ProfilePane
                  view={view}
                  profile={profile}
                  version={version}
                  control={control}
                  options={options}
                  playing={playing}
                  imports={imports}
                  deletions={deletions}
                  reviewRef={headerReview}
                />
              </Pane>
            )}
            {place === "settings" && (
              <Pane>
                <SettingsPane
                  versions={{
                    installed: installed.state,
                    onRetry: () => {
                      setRetriedInSettings(true);
                      installed.retry();
                    },
                    deletion: versionDeletion,
                    off:
                      game.session.status !== "idle"
                        ? STOP_GAME_FIRST
                        : versionWork !== null && versionWork !== "delete"
                          ? versionWaits[versionWork]
                          : null,
                    check: latestCheck,
                    importing: versionImport,
                    importOff: versionWork !== null && versionWork !== "import" ? versionWaits[versionWork] : null,
                    apksOff: importPlayBlock?.text ?? null,
                    play: retried ?? settingsPlayBlock,
                    retrying: retried !== null,
                    retryPressed: retryNews !== null,
                    // Offered only while unseen: an update left pending by a repeat would bring the line back as it is let go.
                    onRetryShown: retryNews === "unseen" ? () => setRetryNews("seen") : null,
                    onReview: () => {
                      setTermsFromSettings(true);
                      terms.review();
                    },
                    onRetrySetup: () => {
                      setTermsFromSettings(true);
                      setRetried(settingsPlayBlock);
                      setRetryNews("unseen");
                      terms.retry();
                    },
                    reviewRef: settingsReview,
                  }}
                />
              </Pane>
            )}
            {/* The frame's one live region for downloads, wherever they started. Not a status role: the account corner's
                region is the frame's status. */}
            <p aria-live="polite" aria-atomic="true" data-testid="download-announcer" className="sr-only">
              {announcement}
            </p>
            {/* Held by the frame, so an import or delete that ends away from Settings is still said. */}
            <p aria-live="polite" aria-atomic="true" data-testid="version-announcer" className="sr-only">
              {versionImport.finished !== null
                ? importedVersion(versionImport.finished)
                : versionDeletion.finished !== null && deletedVersion(versionDeletion.finished)}
            </p>
          </div>
        </main>
        {paneScroll.cues}
        <DropOutline shown={filesOver && takesDrop && !playing && !underModal} />
      </div>
      {/* On a profile, focus goes to the header's Review terms if it shows one, or to the main action when the terms
          were opened from there. Elsewhere it goes back to the selected sidebar item. */}
      <PlayTermsDialog terms={terms} onClosed={afterTerms} />
      <NewProfileDialog
        open={creating}
        onOpenChange={setCreating}
        versions={{
          choices: version.choices,
          installed: installedNames,
          loading: version.loading,
          listFailed: version.listFailed,
          onRetryList: remote.retry,
          canDownload:
            !versionImport.running && downloadBlock(account.state, terms, download.state, deletingVersion) === null,
        }}
        onCreated={onCreated}
        onClosed={afterNewProfile}
      />
      <RenameProfileDialog
        profile={renaming}
        onCancel={() => setRenaming(null)}
        onRenamed={onRenamed}
        onGone={removed}
        onClosed={afterOptions}
      />
      <WindowSizeDialog
        profile={resizing}
        onCancel={() => setResizing(null)}
        onSaved={onResized}
        onGone={removed}
        onClosed={afterOptions}
      />
      <DeleteProfileDialog
        profile={profileDeletion.asked}
        deleting={profileDeletion.running}
        worldsChanging={
          profileDeletion.asked !== null &&
          (imports.busyId === profileDeletion.asked.id || deletions.runningFor(profileDeletion.asked.id))
        }
        onConfirm={() => {
          deleteSent.current = true;
          profileDeletion.confirm();
        }}
        onCancel={profileDeletion.cancel}
        onClosed={afterDelete}
      />
    </div>
  );
}
