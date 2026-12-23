import { describe, expect, it } from "vitest";
import type { GoogleAccountState } from "../google/useGoogleAccount";
import type { Terms } from "../versions/downloadBlock";
import type { GameView } from "../game/gameView";
import type { DownloadState } from "../versions/useDownload";
import { mainAction } from "./headerAction";

const signedIn: GoogleAccountState = { status: "signed_in", email: "player@example.com", failure: null };
const ready = { state: { status: "not_required" }, termsRequired: false, ready: true } as Terms;
const idle: DownloadState = { status: "idle" };

function action({
  account = signedIn,
  terms = ready,
  download = idle,
  version = "1.21.80.03" as string | null,
  installed = ["1.21.72.01"] as readonly string[] | null,
  game = { status: "ready" } as GameView,
  importing = false,
} = {}) {
  return mainAction({ account, terms, download, version, installed, game, importing });
}

const play = { kind: "play", state: "on", reason: null };

describe("mainAction", () => {
  it("asks to sign in while signed out or signing in, whatever the version", () => {
    expect(action({ account: { status: "signed_out", failure: null } })).toEqual({ kind: "sign_in", waiting: false });
    expect(action({ account: { status: "signing_in" }, version: null })).toEqual({ kind: "sign_in", waiting: true });
  });

  it("offers Play for an installed version and Download for one that isn't", () => {
    expect(action({ version: "1.21.72.01" })).toEqual(play);
    expect(action()).toMatchObject({ kind: "download", off: false, reason: null });
  });

  it("keeps Download off beside the picker until a version is chosen", () => {
    expect(action({ version: null })).toMatchObject({
      kind: "download",
      off: true,
      reason: { text: "Choose a version", beside: true },
    });
  });

  it("shows a busy Download, with no line, while a check runs", () => {
    const checking = { state: { status: "checking", changed: false }, termsRequired: false, ready: false } as Terms;
    expect(action({ terms: checking })).toMatchObject({ kind: "download", off: true, busy: true, reason: null });
    expect(action({ account: { status: "loading" } })).toEqual({ kind: "checking" });
  });

  it("says to wait for an import only once no account or terms reason holds Download off", () => {
    const waiting = { reason: { text: "Wait for the import to finish" } };
    expect(action({ importing: true })).toMatchObject(waiting);

    const required = { state: { status: "required" }, termsRequired: true, ready: false } as Terms;
    expect(action({ importing: true, terms: required })).toMatchObject({
      off: true,
      reason: { text: "Accept Google Play's terms to download", action: "review" },
    });
    expect(action({ importing: true, account: { status: "error" } as GoogleAccountState })).toMatchObject({
      off: true,
      reason: { text: "Couldn't check the Google account. Retry it in the sidebar." },
    });
  });

  it("names the other version downloading in one muted line", () => {
    const download: DownloadState = {
      status: "running",
      name: "1.21.60.10",
      phase: "downloading",
      files: [],
      planned: null,
      current: null,
      shown: 0,
      cancelling: false,
    };
    expect(action({ download })).toMatchObject({
      kind: "download",
      off: true,
      reason: { text: "1.21.60.10 is downloading. One version downloads at a time.", tone: "muted", action: null },
    });
  });

  it("reads Downloading while this version downloads, and waits for the installed list once it finished", () => {
    const running: DownloadState = {
      status: "running",
      name: "1.21.80.03",
      phase: "starting",
      files: [],
      planned: null,
      current: null,
      shown: 0,
      cancelling: false,
    };
    expect(action({ download: running })).toMatchObject({ kind: "download", running: true, busy: true, off: true });
    const finished: DownloadState = { status: "finished", name: "1.21.80.03" };
    expect(action({ download: finished })).toMatchObject({ kind: "download", busy: true, off: true });
    expect(action({ download: finished, installed: ["1.21.80.03"] })).toEqual(play);
  });

  it("turns Download into Retry after a failure, with the failure in one line", () => {
    const failed: DownloadState = { status: "failed", name: "1.21.80.03", kind: "network" };
    expect(action({ download: failed })).toMatchObject({
      kind: "download",
      off: false,
      retry: true,
      reason: { tone: "danger", alert: true, text: "Couldn't download. Check your connection." },
    });
  });

  it("offers Play once a download is refused as already installed, before the installed list holds it", () => {
    const failed: DownloadState = { status: "failed", name: "1.21.80.03", kind: "already_installed" };
    expect(action({ download: failed })).toEqual(play);
    expect(action({ download: failed, installed: null })).toEqual(play);
  });

  it("keeps Download for the profile's version when another version is refused as already installed", () => {
    const failed: DownloadState = { status: "failed", name: "1.21.70.03", kind: "already_installed" };
    expect(action({ download: failed })).toEqual({
      kind: "download",
      off: false,
      busy: false,
      running: false,
      retry: false,
      reason: null,
    });
  });

  it("says the game couldn't be saved when its folder can't be written", () => {
    const failed: DownloadState = { status: "failed", name: "1.21.80.03", kind: "folder_unwritable" };
    expect(action({ download: failed })).toMatchObject({
      kind: "download",
      off: false,
      reason: { tone: "danger", alert: true, text: "Couldn't save the game. Restart your Mac and try again." },
    });
  });

  it("greys Play, busy, while the game check runs, and with the check's reason when it refuses", () => {
    const installed = { version: "1.21.72.01" };
    expect(action({ ...installed, game: { status: "checking" } })).toEqual({
      kind: "play",
      state: "checking",
      reason: null,
    });
    expect(action({ ...installed, game: { status: "blocked", reason: "This version can't be played yet" } })).toEqual({
      kind: "play",
      state: "off",
      reason: "This version can't be played yet",
    });
  });

  it("keeps T-040's rules ahead of the check: a missing version is still Download", () => {
    expect(action({ game: { status: "blocked", reason: "Minecraft is already running" } })).toMatchObject({
      kind: "download",
    });
  });

  it("shows a busy Play while starting, then Stop, then a busy Stopping", () => {
    expect(action({ version: "1.21.72.01", game: { status: "starting" } })).toEqual({
      kind: "play",
      state: "starting",
      reason: null,
    });
    expect(action({ version: "1.21.72.01", game: { status: "playing" } })).toEqual({ kind: "stop", stopping: false });
    expect(action({ version: "1.21.72.01", game: { status: "stopping" } })).toEqual({ kind: "stop", stopping: true });
  });

  it("keeps Stop while this profile's game runs, whatever the account or version", () => {
    expect(action({ account: { status: "signed_out", failure: null }, game: { status: "playing" } })).toEqual({
      kind: "stop",
      stopping: false,
    });
    expect(action({ version: null, game: { status: "stopping" } })).toEqual({ kind: "stop", stopping: true });
  });
});

describe("mainAction for an installed version whose launch files are missing or wrong", () => {
  const installed = { version: "1.21.72.01", game: { status: "missing_files" } as GameView };

  it("offers Download, on, rather than the greyed Play", () => {
    expect(action(installed)).toEqual({ kind: "download", off: false, busy: false, running: false, retry: false, reason: null });
  });

  it("keeps Download off only for downloadBlock's reasons", () => {
    const terms = { state: { status: "required" }, termsRequired: true, ready: false } as Terms;
    expect(action({ ...installed, terms })).toMatchObject({
      kind: "download",
      off: true,
      reason: { text: "Accept Google Play's terms to download", action: "review" },
    });
    const other: DownloadState = {
      status: "running",
      name: "1.21.80.03",
      phase: "downloading",
      files: [],
      planned: null,
      current: null,
      shown: 0,
      cancelling: false,
    };
    expect(action({ ...installed, download: other })).toMatchObject({
      kind: "download",
      off: true,
      reason: { text: "1.21.80.03 is downloading. One version downloads at a time.", tone: "muted" },
    });
    expect(action({ ...installed, account: { status: "signed_out", failure: null } })).toEqual({
      kind: "sign_in",
      waiting: false,
    });
  });

  it("reads Downloading while that version's download runs", () => {
    const running: DownloadState = {
      status: "running",
      name: "1.21.72.01",
      phase: "downloading",
      files: [],
      planned: null,
      current: null,
      shown: 0,
      cancelling: false,
    };
    expect(action({ ...installed, download: running })).toMatchObject({
      kind: "download",
      off: true,
      busy: true,
      running: true,
    });
  });

  it("shows a failed download's line with Retry on, not Play", () => {
    const failed: DownloadState = { status: "failed", name: "1.21.72.01", kind: "check_failed" };
    expect(action({ ...installed, download: failed })).toMatchObject({
      kind: "download",
      off: false,
      retry: true,
      reason: { text: "Download failed. Try again.", tone: "danger", alert: true },
    });
  });

  it("offers Download again when the check after a finished download still finds files missing", () => {
    const finished: DownloadState = { status: "finished", name: "1.21.72.01" };
    expect(action({ ...installed, download: finished })).toMatchObject({ kind: "download", off: false, busy: false });
    expect(action({ ...installed, download: finished, game: { status: "checking" } })).toEqual({
      kind: "play",
      state: "checking",
      reason: null,
    });
    expect(action({ ...installed, download: finished, game: { status: "ready" } })).toEqual(play);
  });

  it("offers Retry when a download is refused as already installed but the files are still missing", () => {
    const failed: DownloadState = { status: "failed", name: "1.21.72.01", kind: "already_installed" };
    expect(action({ ...installed, download: failed })).toMatchObject({ kind: "download", off: false, retry: true });
  });

  it("offers Download, not Retry, after a cancel or a terms failure", () => {
    const cancelled: DownloadState = { status: "cancelled", name: "1.21.72.01" };
    expect(action({ ...installed, download: cancelled })).toMatchObject({ kind: "download", retry: false });
    const terms: DownloadState = { status: "failed", name: "1.21.72.01", kind: "terms_changed" };
    expect(action({ ...installed, download: terms })).toMatchObject({ kind: "download", retry: false });
  });

  it("keeps the greyed Play for the check's other refusals", () => {
    const game: GameView = { status: "blocked", reason: "Playing isn't available yet" };
    expect(action({ version: "1.21.72.01", game })).toEqual({
      kind: "play",
      state: "off",
      reason: "Playing isn't available yet",
    });
  });
});
