import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { MainAction } from "./headerAction";
import { Library } from "./Library";
import { MainActionButton } from "./MainAction";

const { invoke, channels } = vi.hoisted(() => ({
  invoke: vi.fn(),
  channels: [] as { onmessage: (message: unknown) => void }[],
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invoke(...args),
  Channel: class {
    onmessage: (message: unknown) => void = () => {};
    constructor() {
      channels.push(this);
    }
  },
}));

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.80.03" },
  { id: "p2", name: "Creative builds", version: "1.21.72.01" },
  { id: "p3", name: "Fresh", version: null },
];

const remote = [
  { name: "1.21.80.03", code: 4, beta: false, runs_on_this_mac: true },
  { name: "1.21.72.01", code: 3, beta: false, runs_on_this_mac: true },
];

const signedIn = { state: "signed_in", email: "player@example.com" };

function backend({
  account = async (): Promise<unknown> => signedIn,
  setup = async (): Promise<unknown> => ({ state: "not_required" }),
  installed = async (): Promise<unknown> => [{ name: "1.21.72.01" }],
  download = (): Promise<unknown> => new Promise(() => {}),
  signIn = async (): Promise<unknown> => signedIn,
  accept = async (): Promise<unknown> => "accepted",
  // The greyed Play these tests draw is the check's: the engine isn't built.
  check = async (): Promise<unknown> => ({ state: "engine_missing" }),
} = {}) {
  invoke.mockImplementation((command: string) => {
    switch (command) {
      case "google_status":
        return account();
      case "google_sign_in":
        return signIn();
      case "google_setup":
        return setup();
      case "google_accept_terms":
        return accept();
      case "profiles_list":
        return Promise.resolve(profiles);
      case "versions_installed":
        return installed();
      case "versions_remote":
        return Promise.resolve(remote);
      case "versions_download":
        return download();
      case "versions_download_cancel":
        return Promise.resolve(true);
      case "game_check":
        return check();
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
}

// The profile's pane, not all of main: Get the game stays mounted, hidden, beside it.
const main = () => screen.getByTestId("profile-pane");
const nav = () => screen.getByRole("navigation", { name: "Library" });
const sidebarItem = (name: string) => within(nav()).getByRole("button", { name });
const mainButton = (name: string) => within(main()).getByRole("button", { name });
const findMainButton = (name: string) => within(main()).findByRole("button", { name });
const calls = (command: string) => invoke.mock.calls.filter(([called]) => called === command);
const send = (message: object) => act(() => channels.at(-1)!.onmessage(message));

async function openProfile(name: string) {
  await userEvent.click(await within(nav()).findByRole("button", { name }));
}

describe("The profile header's main action", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
    channels.length = 0;
  });

  it("asks to sign in while signed out, with the corner's sign-in", async () => {
    backend({ account: async () => ({ state: "signed_out" }) });
    render(<Library />);

    const button = await findMainButton("Sign in to play");
    expect(button).toHaveAccessibleDescription("Use the Google account that owns the game.");
    expect(button).not.toHaveAttribute("aria-disabled");
    expect(within(main()).queryByRole("button", { name: "Download" })).toBeNull();

    await userEvent.click(button);

    expect(calls("google_sign_in")).toHaveLength(1);
    // Signed in, the same button becomes Download for this profile's version, and keeps focus.
    await vi.waitFor(() => expect(mainButton("Download")).not.toHaveAttribute("aria-disabled"));
    expect(mainButton("Download")).toHaveFocus();
    expect(within(nav()).getByRole("button", { name: "Account" })).toBeInTheDocument();
  });

  it("keeps Sign in to play busy while Google's window is open, and signs in once", async () => {
    backend({ account: async () => ({ state: "signed_out" }), signIn: () => new Promise(() => {}) });
    render(<Library />);
    const button = await findMainButton("Sign in to play");

    await userEvent.click(button);
    await userEvent.click(button);

    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).toHaveAttribute("aria-busy", "true");
    expect(button).toHaveAccessibleDescription("Use the Google account that owns the game.");
    expect(calls("google_sign_in")).toHaveLength(1);
  });

  it("draws Play greyed for an installed version, with its reason in a tooltip on press", async () => {
    backend();
    render(<Library />);
    await openProfile("Creative builds");

    const play = await findMainButton("Play");
    expect(play).toHaveAttribute("aria-disabled", "true");
    expect(play).not.toBeDisabled();
    expect(play).toHaveAccessibleDescription("Playing isn't available yet");
    expect(screen.queryByRole("tooltip")).toBeNull();
    const before = invoke.mock.calls.length;

    await userEvent.click(play);

    expect(await screen.findByRole("tooltip")).toHaveTextContent("Playing isn't available yet");
    expect(screen.getByTestId("download-announcer")).toHaveTextContent("Playing isn't available yet");
    expect(invoke.mock.calls.length).toBe(before);
  });

  it("shows Play's reason on keyboard focus too", async () => {
    backend();
    render(<Library />);
    await openProfile("Creative builds");
    const play = await findMainButton("Play");

    act(() => play.focus());

    expect(await screen.findByRole("tooltip")).toHaveTextContent("Playing isn't available yet");
  });

  it("keeps Download off with Choose a version when the profile has none", async () => {
    backend();
    render(<Library />);
    await openProfile("Fresh");

    const download = await findMainButton("Download");
    await vi.waitFor(() => expect(download).toHaveAccessibleDescription("Choose a version"));
    expect(download).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(download);
    expect(calls("versions_download")).toHaveLength(0);
  });

  it("downloads the profile's version, and keeps it running across profiles", async () => {
    backend();
    render(<Library />);
    const download = await findMainButton("Download");
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));

    await userEvent.click(download);
    send({ event: "started" });
    send({ event: "progress", file: "base.apk", done: 10, total: 100 });

    expect(calls("versions_download")).toEqual([["versions_download", { name: "1.21.80.03", onEvent: channels[0] }]]);
    expect(mainButton("Downloading")).toHaveAttribute("aria-disabled", "true");
    expect(within(main()).getByRole("progressbar", { name: "base.apk" })).toHaveAttribute("aria-valuenow", "10");
    expect(mainButton("Cancel download")).toBeEnabled();
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.80.03 · Downloading");
    expect(within(main()).queryByText("Not downloaded")).toBeNull();

    await userEvent.click(sidebarItem("Fresh"));
    await userEvent.click(sidebarItem("Get the game"));
    const row = screen.getByRole("button", { name: "Download 1.21.72.01" });
    expect(row).toBeDisabled();
    expect(row).toHaveAccessibleDescription("1.21.80.03 is downloading. One version downloads at a time.");
    await userEvent.click(sidebarItem("Survival"));

    expect(calls("versions_download_cancel")).toHaveLength(0);
    expect(calls("versions_download")).toHaveLength(1);
    expect(within(main()).getByRole("progressbar", { name: "base.apk" })).toHaveAttribute("aria-valuenow", "10");
  });

  it("keeps the header's Download off while Get the game's download runs", async () => {
    backend();
    render(<Library />);
    await findMainButton("Download");
    await userEvent.click(sidebarItem("Get the game"));
    const row = await screen.findByRole("button", { name: "Download 1.21.72.01" });
    await vi.waitFor(() => expect(row).toBeEnabled());
    await userEvent.click(row);
    await userEvent.click(sidebarItem("Survival"));

    const download = mainButton("Download");
    expect(download).toHaveAttribute("aria-disabled", "true");
    expect(download).toHaveAccessibleDescription("1.21.72.01 is downloading. One version downloads at a time.");
    expect(within(main()).queryByRole("progressbar")).toBeNull();
    await userEvent.click(download);
    expect(calls("versions_download")).toHaveLength(1);
  });

  it("turns into Play once a finished download is in the installed list", async () => {
    let installed = [{ name: "1.21.72.01" }];
    backend({ installed: async () => installed });
    render(<Library />);
    const download = await findMainButton("Download");
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(download);
    send({ event: "started" });
    const before = calls("versions_installed").length;

    installed = [{ name: "1.21.80.03" }, { name: "1.21.72.01" }];
    send({ event: "finished", path: "/data/versions/1.21.80.03", apks_left: 0 });

    await vi.waitFor(() => expect(mainButton("Play")).toHaveAttribute("aria-disabled", "true"));
    expect(calls("versions_installed")).toHaveLength(before + 1);
    expect(mainButton("Play")).toHaveFocus();
    expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.80.03");
    expect(within(main()).queryByText(/versions/)).toBeNull();
  });

  it("says why a download failed in one line, and offers Download again", async () => {
    backend();
    render(<Library />);
    const download = await findMainButton("Download");
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(download);
    send({ event: "failed", kind: "network" });

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't download\. Check your connection\.$/);
    expect(mainButton("Download")).not.toHaveAttribute("aria-disabled");

    await userEvent.click(mainButton("Download"));
    expect(calls("versions_download")).toHaveLength(2);
  });

  it("keeps Download off with Review terms while Google's terms wait, and never accepts them", async () => {
    backend({ setup: async () => ({ state: "required", content: "<p>Play terms</p>" }) });
    render(<Library />);
    await userEvent.click(await screen.findByRole("button", { name: "Not now" }));

    const download = mainButton("Download");
    await vi.waitFor(() => expect(download).toHaveAccessibleDescription("Accept Google Play's terms to download"));
    expect(download).toHaveAttribute("aria-disabled", "true");
    const review = mainButton("Review terms");
    expect(review).toHaveFocus();

    await userEvent.click(review);
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(calls("google_accept_terms")).toHaveLength(0);
    expect(calls("versions_download")).toHaveLength(0);
  });

  it("reads the terms again, accepting nothing, when a download fails on them", async () => {
    backend();
    render(<Library />);
    const download = await findMainButton("Download");
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(download);
    const setups = calls("google_setup").length;

    send({ event: "failed", kind: "terms_changed" });

    await vi.waitFor(() => expect(calls("google_setup")).toHaveLength(setups + 1));
    expect(calls("google_accept_terms")).toHaveLength(0);
    expect(within(main()).queryByText(/Google changed its terms/)).toBeNull();
  });

  it("shows a failed account check as one line", async () => {
    backend({ account: async () => Promise.reject("network") });
    render(<Library />);

    const download = await findMainButton("Download");
    await vi.waitFor(() =>
      expect(download).toHaveAccessibleDescription("Couldn't check the Google account. Retry it in the sidebar."),
    );
    expect(download).toHaveAttribute("aria-disabled", "true");
    expect(within(main()).getAllByText(/Couldn't check the Google account/)).toHaveLength(1);
  });

  it("shows a failed Play setup with Retry, which only reads the terms", async () => {
    let fail = true;
    backend({ setup: async () => (fail ? Promise.reject("network") : { state: "not_required" }) });
    render(<Library />);

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't set up Google Play\./);
    fail = false;
    fireEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    await vi.waitFor(() => expect(mainButton("Download")).not.toHaveAttribute("aria-disabled"));
    expect(calls("google_accept_terms")).toHaveLength(0);
  });

  it("turns a refusal as already installed into Play and reads the installed list again", async () => {
    let installed = [{ name: "1.21.72.01" }];
    backend({ installed: async () => installed, download: async () => Promise.reject("already_installed") });
    render(<Library />);
    const download = await findMainButton("Download");
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    const before = calls("versions_installed").length;
    installed = [{ name: "1.21.80.03" }, { name: "1.21.72.01" }];

    await userEvent.click(download);

    await vi.waitFor(() => expect(mainButton("Play")).toHaveAttribute("aria-disabled", "true"));
    await vi.waitFor(() => expect(calls("versions_installed")).toHaveLength(before + 1));
    await vi.waitFor(() => expect(sidebarItem("Survival")).toHaveAccessibleDescription("1.21.80.03"));
    expect(screen.getByTestId("download-announcer")).toHaveTextContent(/^$/);
    expect(within(main()).queryByRole("alert")).toBeNull();
    expect(screen.queryByText(/can't be used/)).toBeNull();
    await userEvent.click(sidebarItem("Get the game"));
    const row = screen.getByText("1.21.80.03", { selector: '[data-testid="version-name"]' }).closest("li")!;
    expect(within(row).queryByText(/version/i)).toBeNull();
  });

  it("says the game couldn't be saved when the version folder can't be written, and offers Download again", async () => {
    backend();
    render(<Library />);
    const download = await findMainButton("Download");
    await vi.waitFor(() => expect(download).not.toHaveAttribute("aria-disabled"));
    await userEvent.click(download);
    send({ event: "failed", kind: "folder_unwritable" });

    const alert = await within(main()).findByRole("alert");
    expect(alert).toHaveTextContent(/^Couldn't save the game\. Restart your Mac and try again\.$/);
    expect(alert).not.toHaveTextContent(/space/i);
    expect(mainButton("Download")).not.toHaveAttribute("aria-disabled");
  });

  it("puts focus on the main action once terms reviewed from the header are accepted", async () => {
    let accepted = false;
    backend({
      setup: async () => (accepted ? { state: "not_required" } : { state: "required", content: "<p>Play terms</p>" }),
      accept: async () => {
        accepted = true;
        return "accepted";
      },
    });
    render(<Library />);
    await userEvent.click(await screen.findByRole("button", { name: "Not now" }));
    await userEvent.click(await findMainButton("Review terms"));

    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Accept" }));

    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await vi.waitFor(() => expect(mainButton("Download")).toHaveFocus());
    expect(mainButton("Download")).not.toHaveAttribute("aria-disabled");
    expect(calls("google_accept_terms")).toHaveLength(1);
  });
});

describe("MainActionButton's tooltip", () => {
  const greyed: MainAction = { kind: "play", state: "off", reason: "Playing isn't available yet" };
  const download: MainAction = { kind: "download", off: false, busy: false, running: false, reason: null };
  const button = (action: MainAction) => (
    <MainActionButton
      action={action}
      describedBy={undefined}
      onSignIn={() => {}}
      onDownload={() => {}}
      onPlay={() => {}}
      onPlayOff={() => {}}
      onStop={() => {}}
    />
  );

  it("doesn't open by itself when a greyed Play comes back after the button was something else", async () => {
    const { rerender } = render(button(greyed));
    await userEvent.click(screen.getByRole("button", { name: "Play" }));
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Playing isn't available yet");

    rerender(button(download));
    await vi.waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
    rerender(button(greyed));

    expect(screen.getByRole("button", { name: "Play" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});
