import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useGoogleTerms } from "./useGoogleTerms";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

type Answer = (args?: { shown: string }) => Promise<unknown>;

function backend(commands: Partial<Record<"google_setup" | "google_accept_terms", Answer>>) {
  invoke.mockImplementation((command: string, args?: { shown: string }) => {
    const answer = commands[command as keyof typeof commands];
    if (!answer) throw new Error(`unexpected command ${command}`);
    return answer(args);
  });
}

const required = (content: string) => async () => ({ state: "required", content, marketing_checkbox_text: null });

function calls(command: string) {
  return invoke.mock.calls.filter(([name]) => name === command);
}

describe("useGoogleTerms", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("runs no setup and blocks downloads while signed out", () => {
    backend({});
    const { result } = renderHook(() => useGoogleTerms(false));

    expect(result.current.state).toEqual({ status: "idle" });
    expect(result.current.termsRequired).toBe(false);
    expect(result.current.ready).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("keeps downloads off while terms are required, and turns them on only after Accept", async () => {
    backend({ google_setup: required("Terms v1"), google_accept_terms: async () => "accepted" });
    const { result } = renderHook(() => useGoogleTerms(true));

    await waitFor(() => expect(result.current.state.status).toBe("required"));
    expect(result.current.termsRequired).toBe(true);
    expect(result.current.ready).toBe(false);
    expect(result.current.open).toBe(true);

    act(() => result.current.dismiss());
    expect(result.current.open).toBe(false);
    expect(result.current.termsRequired).toBe(true);
    expect(result.current.ready).toBe(false);
    expect(calls("google_accept_terms")).toHaveLength(0);

    act(() => result.current.review());
    act(() => result.current.accept());
    await waitFor(() => expect(result.current.state.status).toBe("accepted"));
    expect(result.current.termsRequired).toBe(false);
    expect(result.current.ready).toBe(true);
    expect(calls("google_accept_terms")).toEqual([["google_accept_terms", { shown: "Terms v1" }]]);
  });

  it("is ready at once when Google asks for no terms", async () => {
    backend({ google_setup: async () => ({ state: "not_required" }) });
    const { result } = renderHook(() => useGoogleTerms(true));

    await waitFor(() => expect(result.current.ready).toBe(true));
    expect(result.current.termsRequired).toBe(false);
    expect(result.current.open).toBe(false);
  });

  it("stays required, with the reason, when accepting fails", async () => {
    backend({ google_setup: required("Terms v1"), google_accept_terms: async () => Promise.reject("network") });
    const { result } = renderHook(() => useGoogleTerms(true));
    await waitFor(() => expect(result.current.state.status).toBe("required"));

    act(() => result.current.accept());

    await waitFor(() => expect(result.current.state).toMatchObject({ status: "required", failure: "network" }));
    expect(result.current.termsRequired).toBe(true);
    expect(result.current.ready).toBe(false);
    expect(calls("google_accept_terms")).toHaveLength(1);
  });

  it("fetches changed terms again and never accepts them by itself", async () => {
    let setups = 0;
    let refetched: (terms: unknown) => void = () => {};
    backend({
      google_setup: () => {
        setups += 1;
        if (setups === 1) return Promise.resolve({ state: "required", content: "Terms v1" });
        return new Promise((resolve) => (refetched = resolve));
      },
      google_accept_terms: async () => Promise.reject("terms_changed"),
    });
    const { result } = renderHook(() => useGoogleTerms(true));
    await waitFor(() => expect(result.current.state.status).toBe("required"));

    act(() => result.current.accept());

    await waitFor(() => expect(result.current.state).toEqual({ status: "checking", changed: true }));
    expect(result.current.termsRequired).toBe(true);
    expect(result.current.ready).toBe(false);
    expect(result.current.open).toBe(true);
    await act(async () => refetched({ state: "required", content: "Terms v2" }));

    await waitFor(() =>
      expect(result.current.state).toMatchObject({ status: "required", content: "Terms v2", changed: true }),
    );
    expect(result.current.termsRequired).toBe(true);
    expect(result.current.open).toBe(true);
    expect(calls("google_setup")).toHaveLength(2);
    expect(calls("google_accept_terms")).toHaveLength(1);
  });

  it("cannot accept terms that have no visible text", async () => {
    backend({ google_setup: required("<p> </p><script>stolen()</script>"), google_accept_terms: async () => "accepted" });
    const { result } = renderHook(() => useGoogleTerms(true));
    await waitFor(() => expect(result.current.state).toMatchObject({ status: "required", paragraphs: [] }));

    act(() => result.current.accept());

    expect(calls("google_accept_terms")).toHaveLength(0);
    expect(result.current.termsRequired).toBe(true);
    expect(result.current.ready).toBe(false);
  });

  it("retries a failed setup and re-runs it on a new sign-in without accepting anything", async () => {
    let setups = 0;
    backend({
      google_setup: async () => {
        setups += 1;
        if (setups === 1) throw "unusable";
        return { state: "required", content: "Terms v1" };
      },
    });
    const { result, rerender } = renderHook(({ signedIn }) => useGoogleTerms(signedIn), {
      initialProps: { signedIn: true },
    });

    await waitFor(() => expect(result.current.state).toEqual({ status: "check_failed", kind: "unusable" }));
    expect(result.current.ready).toBe(false);
    act(() => result.current.retry());
    await waitFor(() => expect(result.current.state.status).toBe("required"));

    rerender({ signedIn: false });
    expect(result.current.state).toEqual({ status: "idle" });
    rerender({ signedIn: true });
    expect(result.current.state.status).toBe("checking");
    await waitFor(() => expect(result.current.state.status).toBe("required"));

    expect(calls("google_setup")).toHaveLength(3);
    expect(calls("google_accept_terms")).toHaveLength(0);
  });
});
