import type { WindowSize } from "../ipc/profiles";

/** The size a profile with no saved one opens at. */
export const DEFAULT_WINDOW: WindowSize = { width: 1280, height: 720 };

const LARGER: readonly WindowSize[] = [
  { width: 1600, height: 900 },
  { width: 1920, height: 1080 },
  { width: 2560, height: 1440 },
];

// The game window's title bar, which sits above the content a size measures.
const TITLE_BAR = 32;

export const sameSize = (a: WindowSize, b: WindowSize) => a.width === b.width && a.height === b.height;

/**
 * The sizes to offer where `area` is the screen's room beside the menu bar and Dock, smallest first: the default, the
 * listed sizes whose window fits there, and the saved one, which stays even when it is unlisted or too large.
 */
export function windowSizes(area: WindowSize, saved: WindowSize | null): WindowSize[] {
  const sizes = [
    DEFAULT_WINDOW,
    ...LARGER.filter(
      (size) =>
        (size.width <= area.width && size.height + TITLE_BAR <= area.height) ||
        (saved !== null && sameSize(size, saved)),
    ),
  ];
  if (saved !== null && !sizes.some((size) => sameSize(size, saved))) sizes.push(saved);
  return sizes.sort((a, b) => a.width - b.width || a.height - b.height);
}
