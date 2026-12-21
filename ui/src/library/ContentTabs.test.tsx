import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ContentTabs } from "./ContentTabs";
import { Library } from "./Library";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const profiles = [
  { id: "p1", name: "Survival", version: "1.21.72.01" },
  { id: "p2", name: "Creative builds", version: "1.21.72.01" },
];

function backend({ list = async () => profiles }: { list?: () => Promise<unknown> } = {}) {
  invoke.mockImplementation(async (command: string) => {
    if (command === "google_status") return { state: "signed_out" };
    if (command === "profiles_list") return list();
    if (command === "versions_installed") return [{ name: "1.21.72.01" }];
    if (command === "versions_remote") return [];
    return [];
  });
}

const main = () => screen.getByRole("main");
const tabNames = () => screen.getAllByRole("tab").map((tab) => tab.textContent);
const panel = () => screen.getByRole("tabpanel");

describe("The profile's content tabs", () => {
  beforeAll(() => {
    Element.prototype.hasPointerCapture ??= () => false;
    Element.prototype.releasePointerCapture ??= () => {};
    Element.prototype.scrollIntoView ??= () => {};
  });

  beforeEach(() => {
    invoke.mockReset();
  });

  it("sit under the profile header, with Worlds selected at start", async () => {
    backend();
    render(<Library />);

    const list = await within(main()).findByRole("tablist", { name: "Profile content" });
    const heading = screen.getByRole("heading", { level: 1, name: "Survival" });
    expect(heading.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(tabNames()).toEqual(["Worlds", "Add-ons", "Resource packs"]);
    expect(screen.getByRole("tab", { name: "Worlds" })).toHaveAttribute("aria-selected", "true");
    expect(panel()).toHaveAccessibleName("Worlds");
  });

  it("move between tabs with the arrow keys, wrapping at the ends", async () => {
    render(<ContentTabs />);
    screen.getByRole("tab", { name: "Worlds" }).focus();

    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Add-ons" })).toHaveFocus();
    expect(screen.getByRole("tab", { name: "Add-ons" })).toHaveAttribute("aria-selected", "true");
    expect(panel()).toHaveTextContent(/^No add-ons yet$/);

    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Resource packs" })).toHaveAttribute("aria-selected", "true");

    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Worlds" })).toHaveFocus();

    await userEvent.keyboard("{ArrowLeft}");
    expect(screen.getByRole("tab", { name: "Resource packs" })).toHaveFocus();
    expect(screen.getByRole("tab", { name: "Worlds" })).toHaveAttribute("aria-selected", "false");
  });

  it("say one line per panel, with no Import button and no search field", async () => {
    render(<ContentTabs />);
    const lines: string[] = [];
    for (const name of ["Worlds", "Add-ons", "Resource packs"]) {
      await userEvent.click(screen.getByRole("tab", { name }));
      expect(screen.getAllByRole("tabpanel")).toHaveLength(1);
      lines.push(panel().textContent ?? "");
      expect(within(panel()).queryAllByRole("button")).toEqual([]);
    }

    expect(lines).toEqual(["No worlds yet", "No add-ons yet", "No resource packs yet"]);
    expect(screen.queryByRole("button", { name: /import/i })).toBeNull();
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByRole("searchbox")).toBeNull();
  });

  it("keep the chosen tab when another profile is selected", async () => {
    backend();
    render(<Library />);
    await userEvent.click(await within(main()).findByRole("tab", { name: "Resource packs" }));

    await userEvent.click(screen.getByRole("button", { name: "Creative builds" }));

    expect(await screen.findByRole("heading", { level: 1, name: "Creative builds" })).toBeVisible();
    expect(screen.getByRole("tab", { name: "Resource packs" })).toHaveAttribute("aria-selected", "true");
    expect(panel()).toHaveTextContent("No resource packs yet");
  });

  it("don't show while the profiles load or when they can't load", async () => {
    let fail: (reason: unknown) => void = () => {};
    backend({ list: () => new Promise((_, reject) => (fail = reject)) });
    render(<Library />);

    expect(within(main()).getByRole("status", { name: "Loading profile" })).toBeInTheDocument();
    expect(screen.queryByRole("tablist")).toBeNull();

    fail("disk");

    expect(await screen.findByRole("alert")).toHaveTextContent("Couldn't load profiles");
    expect(screen.queryByRole("tablist")).toBeNull();
    expect(screen.queryByText("No worlds yet")).toBeNull();
  });
});
