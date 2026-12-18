import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StrictMode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Library } from "../library/Library";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

type Answer = () => Promise<unknown>;

function backend(commands: Partial<Record<"google_status" | "google_sign_in" | "google_sign_out", Answer>>) {
  invoke.mockImplementation((command: string) => {
    if (command === "versions_remote") return Promise.resolve([]);
    // Play's terms have their own tests (PlayTerms.test.tsx); here Google asks for none.
    if (command === "google_setup") return Promise.resolve({ state: "not_required" });
    const answer = commands[command as keyof typeof commands];
    if (!answer) throw new Error(`unexpected command ${command}`);
    return answer();
  });
}

const signedOut = async () => ({ state: "signed_out" });
const signedIn = async () => ({ state: "signed_in", email: "player@example.com" });

function calls(command: string) {
  return invoke.mock.calls.filter(([name]) => name === command).length;
}

const corner = () => screen.getByTestId("account-slot");

// The frame's single live region for the account; every state change rewrites its text.
function announcer() {
  const regions = within(corner()).getAllByRole("status");
  expect(regions).toHaveLength(1);
  return regions[0]!;
}

async function openMenu() {
  await userEvent.click(await screen.findByRole("button", { name: "Account" }));
  return screen.findByRole("menu");
}

async function confirmSignOut() {
  const menu = await openMenu();
  await userEvent.click(within(menu).getByRole("menuitem", { name: "Sign out" }));
  return screen.findByRole("alertdialog", { name: "Sign out of Google?" });
}

describe("The account corner", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("shows a placeholder while the account is being checked", () => {
    backend({ google_status: () => new Promise(() => {}) });
    render(<Library />);

    expect(within(corner()).getByTestId("account-loading")).toBeInTheDocument();
    expect(within(corner()).queryByRole("button")).toBeNull();
    expect(announcer()).toHaveTextContent("");
  });

  it("shows only Sign in while signed out: no card, notice or credential field", async () => {
    backend({ google_status: signedOut });
    const { container } = render(<Library />);

    const signIn = await within(corner()).findByRole("button", { name: "Sign in" });
    expect(corner()).toHaveTextContent(/^Sign in$/);
    expect(container).not.toHaveTextContent(/Before you sign in|Google account|password|Keychain/);
    expect(container.querySelector("input, textarea, select")).toBeNull();
    expect(signIn).toHaveAttribute("aria-disabled", "false");
  });

  it("shows a spinner named Signing in while Google's window is open, and ignores a second click", async () => {
    backend({ google_status: signedOut, google_sign_in: () => new Promise(() => {}) });
    render(<Library />);

    const button = await screen.findByRole("button", { name: "Sign in" });
    await userEvent.click(button);

    expect(button).toHaveAccessibleName("Signing in");
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).toHaveFocus();
    expect(announcer()).toHaveTextContent("Signing in");
    await userEvent.click(button);
    expect(calls("google_sign_in")).toBe(1);
  });

  it("puts the avatar in the corner once sign-in finishes, with focus on it", async () => {
    backend({ google_status: signedOut, google_sign_in: signedIn });
    render(<Library />);

    await userEvent.click(await screen.findByRole("button", { name: "Sign in" }));

    const avatar = await screen.findByRole("button", { name: "Account" });
    expect(avatar).toHaveTextContent("pplayer@example.com");
    expect(avatar).toHaveAttribute("aria-haspopup", "menu");
    await vi.waitFor(() => expect(avatar).toHaveFocus());
    expect(announcer()).toHaveTextContent("Signed in as player@example.com.");
    expect(screen.queryByRole("button", { name: "Sign in" })).toBeNull();
  });

  it("shows nothing extra after a cancelled sign-in", async () => {
    backend({ google_status: signedOut, google_sign_in: () => Promise.reject("cancelled") });
    render(<Library />);
    const button = await screen.findByRole("button", { name: "Sign in" });

    await userEvent.click(button);

    await vi.waitFor(() => expect(button).toHaveAccessibleName("Sign in"));
    expect(button).toHaveAttribute("aria-disabled", "false");
    expect(within(corner()).queryByRole("alert")).toBeNull();
    expect(corner()).toHaveTextContent(/^Sign in$/);
    expect(announcer()).toHaveTextContent("");
  });

  it.each([
    ["timed_out", "Sign-in timed out. Try again."],
    ["refused", "Google refused the sign-in. Try again or use another account."],
    ["network", "Couldn't reach Google. Check your connection."],
    ["store", "Couldn't save to the Keychain. Allow its prompt, then try again."],
    ["window", "Close the other Google window, then try again."],
    ["unknown", "Sign-in didn't finish. Try again."],
  ] as const)("shows one line for a %s sign-in and lets the user try again", async (kind, line) => {
    let attempts = 0;
    backend({
      google_status: signedOut,
      google_sign_in: async () => {
        attempts += 1;
        if (attempts === 1) throw kind;
        return { state: "signed_in", email: "player@example.com" };
      },
    });
    render(<Library />);

    await userEvent.click(await screen.findByRole("button", { name: "Sign in" }));

    const alerts = await within(corner()).findAllByRole("alert");
    expect(alerts).toHaveLength(1);
    expect(alerts[0]).toHaveTextContent(line);

    await userEvent.click(screen.getByRole("button", { name: "Sign in" }));

    expect(await screen.findByRole("button", { name: "Account" })).toBeInTheDocument();
    expect(within(corner()).queryByRole("alert")).toBeNull();
  });

  it("offers Retry when the account check fails", async () => {
    let checks = 0;
    backend({
      google_status: async () => {
        checks += 1;
        if (checks === 1) throw "store";
        return { state: "signed_out" };
      },
    });
    render(<Library />);

    const alert = await within(corner()).findByRole("alert");
    expect(alert).toHaveTextContent("Couldn't check the account");
    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    const signIn = await screen.findByRole("button", { name: "Sign in" });
    expect(within(corner()).queryByRole("alert")).toBeNull();
    expect(checks).toBe(2);
    await vi.waitFor(() => expect(signIn).toHaveFocus());
  });

  it("moves focus to the avatar when a retried check finds an account", async () => {
    let checks = 0;
    backend({
      google_status: async () => {
        checks += 1;
        if (checks === 1) throw "network";
        return { state: "signed_in", email: "player@example.com" };
      },
    });
    render(<Library />);

    await userEvent.click(within(await within(corner()).findByRole("alert")).getByRole("button", { name: "Retry" }));

    const avatar = await screen.findByRole("button", { name: "Account" });
    await vi.waitFor(() => expect(avatar).toHaveFocus());
  });

  it("keeps focus on Retry when the retried check fails again", async () => {
    backend({ google_status: () => Promise.reject("store") });
    render(<Library />);

    await userEvent.click(within(await within(corner()).findByRole("alert")).getByRole("button", { name: "Retry" }));

    await vi.waitFor(() => expect(calls("google_status")).toBe(2));
    const retry = await within(corner()).findByRole("button", { name: "Retry" });
    await vi.waitFor(() => expect(retry).toHaveFocus());
  });

  it("opens a menu with the e-mail and Sign out", async () => {
    backend({ google_status: signedIn });
    render(<Library />);

    const avatar = await screen.findByRole("button", { name: "Account" });
    const menu = await openMenu();

    expect(avatar).toHaveAttribute("aria-expanded", "true");
    expect(menu).toHaveTextContent("player@example.com");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Sign out"]);
    expect(calls("google_sign_out")).toBe(0);
  });

  it.each([
    ["Enter", "{Enter}"],
    ["Space", " "],
    ["ArrowDown", "{ArrowDown}"],
  ])("opens the menu with %s and closes it with Escape, back on the avatar", async (_, key) => {
    backend({ google_status: signedIn });
    render(<Library />);
    const avatar = await screen.findByRole("button", { name: "Account" });

    avatar.focus();
    await userEvent.keyboard(key);
    const menu = await screen.findByRole("menu");
    await vi.waitFor(() => expect(within(menu).getByRole("menuitem", { name: "Sign out" })).toHaveFocus());

    await userEvent.keyboard("{Escape}");

    expect(screen.queryByRole("menu")).toBeNull();
    await vi.waitFor(() => expect(avatar).toHaveFocus());
  });

  it("asks once, with only a title, Cancel and Sign out, and does nothing on Cancel", async () => {
    backend({ google_status: signedIn, google_sign_out: signedOut });
    render(<Library />);

    const dialog = await confirmSignOut();

    expect(dialog).toHaveTextContent(/^Sign out of Google\?CancelSign out$/);
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual(["Cancel", "Sign out"]);
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    expect(calls("google_sign_out")).toBe(0);

    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(screen.queryByRole("alertdialog")).toBeNull();
    await vi.waitFor(() => expect(screen.getByRole("button", { name: "Account" })).toHaveFocus());
    expect(calls("google_sign_out")).toBe(0);
  });

  it("closes the confirmation with Escape, back on the avatar", async () => {
    backend({ google_status: signedIn, google_sign_out: signedOut });
    render(<Library />);

    await confirmSignOut();
    await userEvent.keyboard("{Escape}");

    expect(screen.queryByRole("alertdialog")).toBeNull();
    await vi.waitFor(() => expect(screen.getByRole("button", { name: "Account" })).toHaveFocus());
    expect(calls("google_sign_out")).toBe(0);
  });

  it("signs out after confirmation, with focus on Sign in", async () => {
    backend({ google_status: signedIn, google_sign_out: signedOut });
    render(<Library />);

    const dialog = await confirmSignOut();
    await userEvent.click(within(dialog).getByRole("button", { name: "Sign out" }));

    const signIn = await screen.findByRole("button", { name: "Sign in" });
    expect(calls("google_sign_out")).toBe(1);
    expect(screen.queryByRole("button", { name: "Account" })).toBeNull();
    expect(screen.queryByText("player@example.com")).toBeNull();
    await vi.waitFor(() => expect(signIn).toHaveFocus());
  });

  it("stays signed in with one line when sign-out fails, focus back on the avatar", async () => {
    backend({ google_status: signedIn, google_sign_out: () => Promise.reject("store") });
    render(<Library />);

    const dialog = await confirmSignOut();
    await userEvent.click(within(dialog).getByRole("button", { name: "Sign out" }));

    expect(await within(corner()).findByRole("alert")).toHaveTextContent(
      "Couldn't sign out. Allow the Keychain prompt, then try again.",
    );
    const avatar = screen.getByRole("button", { name: "Account" });
    await vi.waitFor(() => expect(avatar).toHaveFocus());
    expect(announcer()).toHaveTextContent("");
  });

  it("names an account with no stored e-mail plainly", async () => {
    backend({ google_status: async () => ({ state: "signed_in" }) });
    render(<Library />);

    const avatar = await screen.findByRole("button", { name: "Account" });
    expect(avatar).toHaveTextContent("GGoogle account");
    expect(announcer()).toHaveTextContent("Signed in to Google.");
  });

  it("never renders a token the backend might send", async () => {
    backend({
      google_status: async () => ({ state: "signed_in", email: "player@example.com", token: "oauth2_4/secret" }),
    });
    const { baseElement } = render(<Library />);

    await openMenu();
    expect(baseElement).not.toHaveTextContent("oauth2_4/secret");
  });

  it("keeps the newest account check when an older one answers late", async () => {
    // Strict Mode runs the check twice and cancels the first; its late answer must not replace the second's.
    const answers: ((value: unknown) => void)[] = [];
    backend({ google_status: () => new Promise((resolve) => answers.push(resolve)) });
    render(
      <StrictMode>
        <Library />
      </StrictMode>,
    );
    expect(answers).toHaveLength(2);

    await act(async () => answers[1]!({ state: "signed_out" }));
    await act(async () => answers[0]!({ state: "signed_in", email: "stale@example.com" }));

    expect(screen.getByRole("button", { name: "Sign in" })).toBeInTheDocument();
    expect(screen.queryByText("stale@example.com")).toBeNull();
  });
});
