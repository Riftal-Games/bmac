import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { hasAccount, useGoogleAccount } from "../google/useGoogleAccount";
import { useGoogleTerms } from "../google/useGoogleTerms";
import { GetTheGame } from "./GetTheGame";
import { useDownload } from "./useDownload";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

type Wire = { name: string; code: number; beta: boolean; runs_on_this_mac: boolean };

const releases: Wire[] = [
  { name: "1.21.72.01", code: 972107201, beta: false, runs_on_this_mac: true },
  { name: "1.21.70.03", code: 972107003, beta: false, runs_on_this_mac: true },
];

const everything: Wire[] = [
  { name: "1.21.80.20", code: 972108020, beta: true, runs_on_this_mac: true },
  ...releases,
  { name: "1.16.40.02", code: 951604002, beta: false, runs_on_this_mac: false },
];

function answer(byAll: (all: boolean) => Promise<Wire[]>) {
  invoke.mockImplementation((command: string, args: { all: boolean }) => {
    if (command === "google_status") return Promise.resolve({ state: "signed_out" });
    if (command !== "versions_remote") throw new Error(`unexpected command ${command}`);
    return byAll(args.all);
  });
}

// The frame owns the account, Play's terms and the download; this stands in for it.
function Screen() {
  const account = useGoogleAccount();
  const terms = useGoogleTerms(hasAccount(account.state));
  const download = useDownload();
  return <GetTheGame account={account.state} terms={terms} download={download} />;
}

function rows() {
  return within(screen.getByRole("list", { name: "Game versions" })).getAllByRole("listitem");
}

describe("GetTheGame", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("lists the versions that run on this Mac in the order the backend sends them", async () => {
    answer(async () => releases);
    render(<Screen />);

    await screen.findByRole("list", { name: "Game versions" });
    expect(rows().map((row) => within(row).getByTestId("version-name").textContent)).toEqual([
      "1.21.72.01",
      "1.21.70.03",
    ]);
    expect(invoke).toHaveBeenCalledWith("versions_remote", { all: false });
    expect(screen.queryByText("Beta")).toBeNull();
    expect(screen.getByRole("switch", { name: "Show all versions" })).not.toBeChecked();
  });

  it("shows no account card, and says to sign in while signed out", async () => {
    answer(async () => releases);
    render(<Screen />);

    await screen.findByRole("list", { name: "Game versions" });
    expect(await screen.findByText("Sign in to download.")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Google account" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Sign in/ })).toBeNull();
    expect(screen.queryByRole("status", { name: /account/i })).toBeNull();
  });

  it("renders a version name as text, never as markup", async () => {
    answer(async () => [{ name: "<img src=x onerror=alert(1)>", code: 1, beta: false, runs_on_this_mac: true }]);
    const { container } = render(<Screen />);

    expect(await screen.findByTestId("version-name")).toHaveTextContent("<img src=x onerror=alert(1)>");
    expect(container.querySelector("img")).toBeNull();
  });

  it("shows a designed loading state while the list is on its way", () => {
    answer(() => new Promise(() => {}));
    render(<Screen />);

    expect(screen.getByRole("status", { name: "Loading game versions" })).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Game versions" })).toBeNull();
  });

  it("explains an empty list and offers to show every version", async () => {
    answer(async (all) => (all ? everything : []));
    render(<Screen />);

    expect(await screen.findByRole("heading", { name: "No versions run on this Mac yet" })).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Game versions" })).toBeNull();

    await userEvent.click(screen.getByRole("button", { name: "Show all versions" }));

    await screen.findByRole("list", { name: "Game versions" });
    expect(rows()).toHaveLength(4);
    expect(screen.getByRole("switch", { name: "Show all versions" })).toBeChecked();
  });

  it("shows a friendly error with the raw message tucked away, and retries", async () => {
    let calls = 0;
    answer(async () => {
      calls += 1;
      if (calls === 1) throw "versiondb: connection refused";
      return releases;
    });
    render(<Screen />);

    const alert = await screen.findByRole("alert");
    expect(within(alert).getByRole("heading", { name: "Couldn't load the version list" })).toBeInTheDocument();
    expect(within(alert).getByText("versiondb: connection refused")).not.toBeVisible();

    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    await screen.findByRole("list", { name: "Game versions" });
    expect(rows()).toHaveLength(2);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(invoke.mock.calls.filter(([command]) => command === "versions_remote")).toHaveLength(2);
  });

  it("shows every version with betas and unsupported versions marked when the toggle is on", async () => {
    answer(async (all) => (all ? everything : releases));
    render(<Screen />);
    await screen.findByRole("list", { name: "Game versions" });

    await userEvent.click(screen.getByRole("switch", { name: "Show all versions" }));

    await vi.waitFor(() => expect(rows()).toHaveLength(4));
    expect(invoke).toHaveBeenLastCalledWith("versions_remote", { all: true });

    const [beta, , , old] = rows();
    expect(within(beta!).getByText("Beta")).toBeInTheDocument();
    expect(within(beta!).queryByText("Won't run on this Mac")).toBeNull();
    expect(within(old!).getByText("Won't run on this Mac")).toBeInTheDocument();
    expect(within(old!).queryByText("Beta")).toBeNull();
  });

  it("ignores a slow answer for the view the user has already left", async () => {
    let finishDefault: (versions: Wire[]) => void = () => {};
    answer((all) =>
      all ? Promise.resolve(everything) : new Promise((resolve) => (finishDefault = resolve)),
    );
    render(<Screen />);

    await userEvent.click(screen.getByRole("switch", { name: "Show all versions" }));
    await vi.waitFor(() => expect(rows()).toHaveLength(4));

    await act(async () => finishDefault(releases));

    expect(rows()).toHaveLength(4);
  });
});
