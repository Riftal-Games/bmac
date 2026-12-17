import { act, render, screen, within } from "@testing-library/react";
import { StrictMode } from "react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { GoogleAccount } from "./GoogleAccount";
import { hasAccount, useGoogleAccount } from "./useGoogleAccount";
import { useGoogleTerms } from "./useGoogleTerms";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

type Answer = () => Promise<unknown>;

function backend(commands: Partial<Record<"google_status" | "google_sign_in" | "google_sign_out", Answer>>) {
  invoke.mockImplementation((command: string) => {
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

function Card() {
  const account = useGoogleAccount();
  return <GoogleAccount account={account} terms={useGoogleTerms(hasAccount(account.state))} />;
}

// The card's single live region; every state change rewrites its text instead of inserting a new status.
function announcer() {
  return screen.getByRole("status");
}

describe("GoogleAccount", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("shows a loading state while the account is being checked", () => {
    backend({ google_status: () => new Promise(() => {}) });
    render(<Card />);

    expect(announcer()).toHaveTextContent("Checking your Google account");
    expect(screen.queryByRole("button", { name: "Sign in with Google" })).toBeNull();
  });

  it("explains the account risk before the first sign-in, with no credential field", async () => {
    backend({ google_status: signedOut });
    const { container } = render(<Card />);

    const notice = await screen.findByRole("note", { name: "Before you sign in" });
    expect(notice).toHaveTextContent("You sign in on Google's own page, in a separate window.");
    expect(notice).toHaveTextContent("bmac does not read your password.");
    expect(notice).toHaveTextContent("bmac is not certified by Google.");
    expect(notice).toHaveTextContent("presents itself to Google Play as an Android device");
    expect(notice).toHaveTextContent("Your account token is kept in the macOS Keychain");
    expect(screen.getByRole("button", { name: "Sign in with Google" })).toBeInTheDocument();
    expect(container.querySelector("input, textarea, select")).toBeNull();
  });

  it("waits for the Google window while signing in, and ignores a second click", async () => {
    backend({ google_status: signedOut, google_sign_in: () => new Promise(() => {}) });
    render(<Card />);

    const button = await screen.findByRole("button", { name: "Sign in with Google" });
    await userEvent.click(button);

    await vi.waitFor(() => expect(announcer()).toHaveTextContent("Waiting for Google"));
    expect(screen.getAllByRole("status")).toHaveLength(1);
    expect(screen.getByText(/Finish signing in in the Google window/)).toBeVisible();
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).toHaveFocus();
    await userEvent.click(button);
    expect(calls("google_sign_in")).toBe(1);
  });

  it("shows the e-mail once sign-in finishes and drops the notice", async () => {
    backend({ google_status: signedOut, google_sign_in: signedIn });
    render(<Card />);

    await userEvent.click(await screen.findByRole("button", { name: "Sign in with Google" }));

    expect(await screen.findByText("player@example.com")).toBeInTheDocument();
    expect(screen.getByText("Signed in as")).toBeInTheDocument();
    expect(announcer()).toHaveTextContent("Signed in as player@example.com");
    expect(screen.queryByRole("note", { name: "Before you sign in" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Sign in with Google" })).toBeNull();
  });

  it("shows an account that is already signed in, without an e-mail if none is stored", async () => {
    backend({ google_status: async () => ({ state: "signed_in" }) });
    render(<Card />);

    expect(await screen.findByText("Signed in to Google")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Sign out" })).toBeInTheDocument();
  });

  it("never renders a token the backend might send", async () => {
    backend({ google_status: async () => ({ state: "signed_in", email: "player@example.com", token: "oauth2_4/secret" }) });
    const { container } = render(<Card />);

    await screen.findByText("player@example.com");
    expect(container).not.toHaveTextContent("oauth2_4/secret");
  });

  it.each([
    ["cancelled", "Sign-in cancelled", "status"],
    ["timed_out", "Sign-in timed out", "alert"],
    ["refused", "Google refused the sign-in", "alert"],
    ["network", "Couldn't reach Google", "alert"],
    ["store", "Couldn't use the Keychain", "alert"],
    ["window", "Couldn't open the sign-in window", "alert"],
  ] as const)("reports a %s sign-in and lets the user try again", async (kind, title, role) => {
    let attempts = 0;
    backend({
      google_status: signedOut,
      google_sign_in: async () => {
        attempts += 1;
        if (attempts === 1) throw kind;
        return { state: "signed_in", email: "player@example.com" };
      },
    });
    render(<Card />);
    const button = await screen.findByRole("button", { name: "Sign in with Google" });

    await userEvent.click(button);

    expect(await screen.findByText(title)).toBeVisible();
    if (role === "alert") expect(screen.getByRole("alert", { name: title })).toBeInTheDocument();
    else expect(announcer()).toHaveTextContent(title);
    expect(screen.getAllByRole("status")).toHaveLength(1);
    expect(button).toHaveAttribute("aria-disabled", "false");
    expect(screen.getByRole("note", { name: "Before you sign in" })).toBeInTheDocument();

    await userEvent.click(button);

    expect(await screen.findByText("player@example.com")).toBeInTheDocument();
    expect(screen.queryByText(title)).toBeNull();
  });

  it("asks for confirmation before signing out, and does nothing on cancel", async () => {
    backend({ google_status: signedIn, google_sign_out: signedOut });
    render(<Card />);

    await userEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Sign out of Google?" });
    expect(dialog).toHaveTextContent("removes the account token from the macOS Keychain");
    expect(calls("google_sign_out")).toBe(0);

    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByText("player@example.com")).toBeInTheDocument();
    expect(calls("google_sign_out")).toBe(0);
  });

  it("signs out after confirmation and offers sign-in again", async () => {
    backend({ google_status: signedIn, google_sign_out: signedOut });
    render(<Card />);

    await userEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Sign out of Google?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Sign out" }));

    const signIn = await screen.findByRole("button", { name: "Sign in with Google" });
    expect(calls("google_sign_out")).toBe(1);
    expect(screen.queryByText("player@example.com")).toBeNull();
    await vi.waitFor(() => expect(signIn).toHaveFocus());
  });

  it("stays signed in and says so when sign-out fails", async () => {
    backend({ google_status: signedIn, google_sign_out: async () => Promise.reject("store") });
    render(<Card />);

    await userEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Sign out" }));

    expect(await screen.findByRole("alert", { name: "Couldn't sign out" })).toBeInTheDocument();
    expect(screen.getByText("player@example.com")).toBeInTheDocument();
    await vi.waitFor(() => expect(screen.getByRole("button", { name: "Sign out" })).toHaveFocus());
  });

  it("keeps keyboard focus in the sign-out dialog and returns it to the trigger", async () => {
    backend({ google_status: signedIn, google_sign_out: signedOut });
    render(<Card />);
    const trigger = await screen.findByRole("button", { name: "Sign out" });

    trigger.focus();
    await userEvent.keyboard("{Enter}");
    let dialog = await screen.findByRole("alertdialog", { name: "Sign out of Google?" });
    const cancel = within(dialog).getByRole("button", { name: "Cancel" });
    const confirm = within(dialog).getByRole("button", { name: "Sign out" });
    expect(cancel).toHaveFocus();

    await userEvent.tab();
    expect(confirm).toHaveFocus();
    await userEvent.tab();
    expect(cancel).toHaveFocus();
    await userEvent.tab({ shift: true });
    expect(confirm).toHaveFocus();

    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await vi.waitFor(() => expect(trigger).toHaveFocus());

    await userEvent.keyboard("{Enter}");
    dialog = await screen.findByRole("alertdialog", { name: "Sign out of Google?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await vi.waitFor(() => expect(trigger).toHaveFocus());
    expect(calls("google_sign_out")).toBe(0);
  });

  it("shows an error when the account check fails, and retries", async () => {
    let checks = 0;
    backend({
      google_status: async () => {
        checks += 1;
        if (checks === 1) throw "store";
        return { state: "signed_out" };
      },
    });
    render(<Card />);

    const alert = await screen.findByRole("alert", { name: "Couldn't check the Google account" });
    await userEvent.click(within(alert).getByRole("button", { name: "Retry" }));

    expect(await screen.findByRole("button", { name: "Sign in with Google" })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps the newest account check when an older one answers late", async () => {
    // Strict Mode runs the check twice and cancels the first; its late answer must not replace the second's.
    const answers: ((value: unknown) => void)[] = [];
    backend({ google_status: () => new Promise((resolve) => answers.push(resolve)) });
    render(
      <StrictMode>
        <Card />
      </StrictMode>,
    );
    expect(answers).toHaveLength(2);

    await act(async () => answers[1]!({ state: "signed_out" }));
    await act(async () => answers[0]!({ state: "signed_in", email: "stale@example.com" }));

    expect(screen.getByRole("button", { name: "Sign in with Google" })).toBeInTheDocument();
    expect(screen.queryByText("stale@example.com")).toBeNull();
  });
});
