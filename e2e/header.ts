import { mkdirSync } from "node:fs";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import { browser, expect } from "@wdio/globals";

// The window's size as tauri.conf.json opens it, and its smallest, `minWidth` by `minHeight`. Both count the title bar,
// so the page inside is shorter.
const OPENING = { width: 1100, height: 720 };
const SMALLEST = { width: 800, height: 520 };
// Room for a font or rounding change of a pixel.
const SLACK = 2;
// A name longer than the header keeps at least this much of itself, which is several letters and an ellipsis.
const NAME_ROOM = 96;

/** `line` is the hint beside the picker or anything under the header: a reason, a failure, Details, the download. */
export type Part = "name" | "options" | "picker" | "action" | "line" | "tabs";

type Box = { part: Part; text: string; left: number; top: number; right: number; bottom: number };

type Header = {
  width: number;
  height: number;
  /** The pane's own sides, past which it clips. */
  pane: { left: number; right: number };
  name: { shown: number; whole: number };
  boxes: Box[];
};

/** The header's parts as drawn, or null while an animation that ends is still running or the header is faded. */
const measure = () =>
  browser.execute(() => {
    const running = document
      .getAnimations()
      .some(
        (animation) =>
          animation.playState === "running" && animation.effect?.getComputedTiming().endTime !== Infinity,
      );
    const header = document.querySelector("main header");
    const name = header?.querySelector("h1");
    const main = document.querySelector("main");
    if (running || !header || !name || !main) return null;
    for (let node: Element | null = header; node; node = node.parentElement) {
      if (getComputedStyle(node).opacity !== "1") return null;
    }
    const boxes: Box[] = [];
    const add = (part: Part, element: Element | null | undefined) => {
      if (!element) return;
      const { left, top, right, bottom } = element.getBoundingClientRect();
      boxes.push({ part, text: (element.textContent ?? "").slice(0, 60), left, top, right, bottom });
    };
    add("name", name);
    add("options", header.querySelector('button[aria-label="Profile options"]'));
    add("picker", header.querySelector('[data-testid="profile-version"]'));
    add("action", header.querySelector("button[data-main-action]"));
    for (const hint of header.querySelectorAll(":scope > span")) if (hint.textContent) add("line", hint);
    for (let below = header.nextElementSibling; below; below = below.nextElementSibling) {
      if (below.querySelector('[data-testid="download-card"]')) {
        add("line", below);
        continue;
      }
      // Each button and each piece of text on its own, as a line's row is as wide as the pane whatever it says.
      const pieces = new Set<Element>(below.querySelectorAll("button"));
      const texts = document.createTreeWalker(below, NodeFilter.SHOW_TEXT);
      for (let text = texts.nextNode(); text; text = texts.nextNode()) {
        const holder = text.parentElement;
        if (holder && text.textContent && !holder.closest("button")) pieces.add(holder);
      }
      for (const piece of pieces) add("line", piece);
    }
    add("tabs", main.querySelector('[role="tablist"]')?.parentElement);
    const pane = main.getBoundingClientRect();
    return {
      width: window.innerWidth,
      height: window.innerHeight,
      pane: { left: pane.left, right: pane.right },
      name: { shown: name.clientWidth, whole: name.scrollWidth },
      boxes,
    };
  }) as Promise<Header | null>;

/** The header once two looks in a row find it the same, which also waits out animations driven from script. */
async function settled(): Promise<Header> {
  let last = "";
  let header: Header | null = null;
  await browser.waitUntil(
    async () => {
      header = await measure();
      const now = JSON.stringify(header);
      const same = header !== null && now === last;
      last = now;
      return same;
    },
    { interval: 150, timeout: 10_000, timeoutMsg: "the profile header never settled" },
  );
  return header!;
}

function problems(header: Header, wanted: Part[]): string[] {
  const found: string[] = [];
  const at = (box: Box) =>
    `${box.part} "${box.text}" [x ${Math.round(box.left)}..${Math.round(box.right)}, ` +
    `y ${Math.round(box.top)}..${Math.round(box.bottom)}]`;
  for (const part of wanted) {
    if (!header.boxes.some((box) => box.part === part)) found.push(`no ${part}`);
  }
  if (header.name.shown < Math.min(header.name.whole, NAME_ROOM) - SLACK) {
    found.push(`the name has ${header.name.shown} px of the ${header.name.whole} it needs`);
  }
  header.boxes.forEach((box, index) => {
    if (box.right - box.left < 1 || box.bottom - box.top < 1) found.push(`${at(box)} has no size`);
    if (
      box.left < header.pane.left - SLACK ||
      box.right > header.pane.right + SLACK ||
      box.top < -SLACK ||
      box.bottom > header.height + SLACK
    ) {
      found.push(`${at(box)} leaves the ${header.width}x${header.height} window`);
    }
    for (const other of header.boxes.slice(index + 1)) {
      const across = Math.min(box.right, other.right) - Math.max(box.left, other.left);
      const down = Math.min(box.bottom, other.bottom) - Math.max(box.top, other.top);
      if (across > SLACK && down > SLACK) found.push(`${at(box)} overlaps ${at(other)}`);
    }
  });
  return found;
}

/** The picker and the main action, where shown, share some of the name's height. */
function offTheNamesRow(header: Header): string[] {
  const name = header.boxes.find((box) => box.part === "name");
  return header.boxes
    .filter((box) => box.part === "picker" || box.part === "action")
    .filter((box) => !name || box.top >= name.bottom || box.bottom <= name.top)
    .map((box) => `the ${box.part} is not on the name's row`);
}

const pageSize = () => browser.execute(() => ({ width: window.innerWidth, height: window.innerHeight }));

/** Sizes the window and waits until the page inside has followed. */
async function resize(size: typeof OPENING, page: typeof OPENING) {
  await browser.setWindowSize(size.width, size.height);
  await browser.waitUntil(async () => isDeepStrictEqual(await pageSize(), page), {
    timeout: 10_000,
    timeoutMsg: `the page never became ${page.width}x${page.height}`,
  });
}

/**
 * Checks the profile header in the window as it is, which must be its opening size, and at the smallest size: each of
 * `wanted` is there, the name has room, and nothing overlaps or leaves the window. Leaves the window as it found it.
 */
export async function expectHeaderFits(state: string, wanted: Part[]) {
  const size = await browser.getWindowSize();
  expect({ state, ...size }).toEqual({ state, ...OPENING });
  const opening = await settled();
  expect({ state, problems: [...problems(opening, wanted), ...offTheNamesRow(opening)] }).toEqual({
    state,
    problems: [],
  });
  const page = await pageSize();
  try {
    await resize(SMALLEST, {
      width: page.width - (OPENING.width - SMALLEST.width),
      height: page.height - (OPENING.height - SMALLEST.height),
    });
    const small = await settled();
    if (process.env.BMAC_SCREENSHOTS === "1") {
      const folder = path.join(import.meta.dirname, "screenshots");
      mkdirSync(folder, { recursive: true });
      await browser.saveScreenshot(path.join(folder, `header-${state.replace(/[^a-z0-9]+/gi, "-")}-800x520.png`));
    }
    const tabs = small.boxes.find((box) => box.part === "tabs");
    console.log(
      `header, ${state}, page ${small.width}x${small.height}: name ${small.name.shown} of ${small.name.whole} px; ` +
        `tab row at y ${Math.round(tabs?.top ?? -1)}..${Math.round(tabs?.bottom ?? -1)}`,
    );
    expect({ state, problems: problems(small, wanted) }).toEqual({ state, problems: [] });
  } finally {
    await resize(OPENING, page);
  }
}
