import { readFileSync } from "node:fs";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { markPointer } from "./pointerMark";

// Vitest hands an imported stylesheet over empty, so this one is read from disk.
const styles = readFileSync("src/styles/index.css", "utf8");

let stop: () => void;

beforeEach(() => {
  stop = markPointer();
  render(
    <>
      {/* A menu's trigger keeps its own press to itself, as Radix's does. */}
      <button type="button" onPointerDown={(event) => (event.preventDefault(), event.stopPropagation())}>
        Menu
      </button>
      <input aria-label="Name" />
    </>,
  );
});

afterEach(() => stop());

const button = () => screen.getByRole("button", { name: "Menu" });
const marked = () => document.documentElement.hasAttribute("data-pointer");

describe("how the player last worked", () => {
  it("is unmarked at the start", () => {
    expect(marked()).toBe(false);
  });

  it("is marked by a press, also one the control keeps to itself", () => {
    fireEvent.pointerDown(button());

    expect(marked()).toBe(true);
  });

  it("is unmarked by a key, but not by a modifier alone", () => {
    fireEvent.pointerDown(button());
    for (const key of ["Shift", "Meta", "Control", "Alt"]) fireEvent.keyDown(button(), { key });
    expect(marked()).toBe(true);

    fireEvent.keyDown(button(), { key: "Escape" });

    expect(marked()).toBe(false);
  });

  it("is not marked by a click with no press, as from the keyboard or VoiceOver", async () => {
    fireEvent.click(button());
    button().focus();
    await userEvent.keyboard("{Enter} ");

    expect(marked()).toBe(false);
  });

  it("starts over once stopped", () => {
    fireEvent.pointerDown(button());

    stop();

    expect(marked()).toBe(false);
    fireEvent.pointerDown(button());
    expect(marked()).toBe(false);
  });
});

describe("the rule for a marked page", () => {
  const [, selector, body] = /\n(:root\[data-pointer\][^{]*)\{([^}]*)\}/.exec(styles) ?? [];
  // jsdom cannot tell focus-visible; the rest of the selector says which elements it speaks of.
  const covers = (element: Element) => element.matches(selector!.trim().replace(":focus-visible", ""));

  it("draws no outline on controls, and leaves text fields theirs", () => {
    fireEvent.pointerDown(button());

    expect(body?.trim()).toBe("outline-style: none;");
    expect(covers(button())).toBe(true);
    expect(covers(screen.getByRole("textbox", { name: "Name" }))).toBe(false);
  });
});
