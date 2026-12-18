import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { VersionPicker } from "./VersionPicker";

beforeAll(() => {
  // Radix Select captures the pointer and scrolls the highlighted option into view; jsdom has neither.
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.releasePointerCapture ??= () => {};
  Element.prototype.scrollIntoView ??= () => {};
});

type Props = Partial<Parameters<typeof VersionPicker>[0]>;

function picker(props: Props = {}) {
  const onChange = props.onChange ?? vi.fn();
  render(
    <VersionPicker
      value="1.21.72.01"
      installed={["1.21.72.01", "1.20.81.01"]}
      available={["1.21.80.03", "1.21.60.10"]}
      loading={false}
      onChange={onChange}
      {...props}
    />,
  );
  return onChange;
}

const trigger = () => screen.getByRole("combobox");
const groupNames = () =>
  within(screen.getByRole("listbox"))
    .getAllByRole("group")
    .map((group) => document.getElementById(group.getAttribute("aria-labelledby") ?? "")?.textContent);
const options = (name: string) =>
  within(screen.getByRole("group", { name }))
    .getAllByRole("option")
    .map((option) => option.textContent);

describe("VersionPicker", () => {
  it("names the trigger after the version, and groups Installed before Available", async () => {
    picker();
    expect(trigger()).toHaveAccessibleName("Version 1.21.72.01");
    expect(trigger()).toHaveTextContent("1.21.72.01");

    await userEvent.click(trigger());

    expect(groupNames()).toEqual(["Installed", "Available"]);
    expect(options("Installed")).toEqual(["1.21.72.01", "1.20.81.01"]);
    expect(options("Available")).toEqual(["1.21.80.03", "1.21.60.10"]);
    expect(screen.getByRole("option", { name: "1.21.72.01" })).toHaveAttribute("data-state", "checked");
    expect(screen.queryByRole("option", { name: /Download/ })).toBeNull();
  });

  it("reads Choose a version when the profile has none", () => {
    picker({ value: null });
    expect(trigger()).toHaveAccessibleName("Choose a version");
    expect(trigger()).toHaveTextContent("Choose a version");
  });

  it("leaves an empty group out", async () => {
    picker({ value: null, installed: [] });
    await userEvent.click(trigger());

    expect(groupNames()).toEqual(["Available"]);
    expect(screen.queryByText("Installed")).toBeNull();
  });

  it("calls onChange once with the chosen version", async () => {
    const onChange = picker();
    await userEvent.click(trigger());
    await userEvent.click(screen.getByRole("option", { name: "1.21.80.03" }));

    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith("1.21.80.03");
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("shows the installed versions while the available ones load", async () => {
    picker({ available: [], loading: true });
    await userEvent.click(trigger());

    expect(options("Installed")).toEqual(["1.21.72.01", "1.20.81.01"]);
    expect(screen.getByRole("status", { name: "Loading versions" })).toBeInTheDocument();
    expect(screen.queryByText("Available")).toBeNull();
  });

  it("opens with Enter, Space or ArrowDown, moves with arrows, and closes on Escape back to the trigger", async () => {
    const onChange = picker();
    const user = userEvent.setup();
    await user.tab();
    expect(trigger()).toHaveFocus();

    await user.keyboard("{Enter}");
    expect(screen.getByRole("listbox")).toBeVisible();
    await vi.waitFor(() => expect(screen.getByRole("option", { name: "1.21.72.01" })).toHaveFocus());
    await user.keyboard("{ArrowDown}");
    await vi.waitFor(() => expect(screen.getByRole("option", { name: "1.20.81.01" })).toHaveFocus());
    await user.keyboard("{ArrowDown}");
    await vi.waitFor(() => expect(screen.getByRole("option", { name: "1.21.80.03" })).toHaveFocus());
    await user.keyboard("{ArrowUp}");
    await vi.waitFor(() => expect(screen.getByRole("option", { name: "1.20.81.01" })).toHaveFocus());
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(trigger()).toHaveFocus();

    await user.keyboard(" ");
    expect(screen.getByRole("listbox")).toBeVisible();
    await user.keyboard("{Escape}");
    expect(trigger()).toHaveFocus();

    await user.keyboard("{ArrowDown}");
    expect(screen.getByRole("listbox")).toBeVisible();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(trigger()).toHaveFocus();
    expect(onChange).not.toHaveBeenCalled();
  });
});
