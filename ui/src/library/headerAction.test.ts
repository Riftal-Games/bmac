import { describe, expect, it } from "vitest";
import type { GoogleAccountState } from "../google/useGoogleAccount";
import type { Terms } from "../versions/downloadBlock";
import type { DownloadState } from "../versions/useDownload";
import type { Refusal } from "../versions/downloadText";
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
  refusal = null as Refusal | null,
} = {}) {
  return mainAction({ account, terms, download, version, installed, refusal });
}

describe("mainAction", () => {
  it("asks to sign in while signed out or signing in, whatever the version", () => {
    expect(action({ account: { status: "signed_out", failure: null } })).toEqual({ kind: "sign_in", waiting: false });
    expect(action({ account: { status: "signing_in" }, version: null })).toEqual({ kind: "sign_in", waiting: true });
  });

  it("offers Play for an installed version and Download for one that isn't", () => {
    expect(action({ version: "1.21.72.01" })).toEqual({ kind: "play" });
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

  it("names the other version downloading in one muted line", () => {
    const download: DownloadState = {
      status: "running",
      name: "1.21.60.10",
      phase: "downloading",
      files: [],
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
      cancelling: false,
    };
    expect(action({ download: running })).toMatchObject({ kind: "download", running: true, busy: true, off: true });
    const finished: DownloadState = { status: "finished", name: "1.21.80.03", path: "/x", apksLeft: 0 };
    expect(action({ download: finished })).toMatchObject({ kind: "download", busy: true, off: true });
    expect(action({ download: finished, installed: ["1.21.80.03"] })).toEqual({ kind: "play" });
  });

  it("keeps Download on after a failure, with the failure in one line", () => {
    const failed: DownloadState = { status: "failed", name: "1.21.80.03", kind: "network" };
    expect(action({ download: failed })).toMatchObject({
      kind: "download",
      off: false,
      reason: { tone: "danger", alert: true, text: "Couldn't download. Check your connection." },
    });
  });

  it("waits for the installed list after a refusal as already installed, then never offers that Download", () => {
    const failed: DownloadState = { status: "failed", name: "1.21.80.03", kind: "already_installed" };
    expect(action({ download: failed, refusal: "pending" })).toMatchObject({
      kind: "download",
      off: true,
      busy: true,
      reason: null,
    });
    expect(action({ download: failed, refusal: "unusable" })).toMatchObject({
      kind: "download",
      off: true,
      reason: { text: "This version can't be used. Choose another version." },
    });
    expect(action({ download: failed, refusal: "installed", installed: ["1.21.80.03"] })).toEqual({ kind: "play" });
  });
});
