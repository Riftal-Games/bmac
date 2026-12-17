/** Seconds a list row waits before it fades in, so a fresh list ripples in from the top; none under reduced motion. */
export function rowDelay(index: number, reduced: boolean): number {
  return reduced ? 0 : Math.min(index, 12) * 0.025;
}
