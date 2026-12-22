import { useSyncExternalStore } from "react";

// Every dialog, sheet and confirmation is one of these. A closed one still in the page, as while it animates out,
// says so in `data-state`.
const dialogs = '[role="dialog"], [role="alertdialog"], [aria-modal="true"], dialog[open]';
const modal = `:is(${dialogs}):not([data-state="closed"])`;

/** Whether a modal is in the page now. A menu is not one. */
export const modalOpen = () => document.querySelector(modal) !== null;

function subscribe(changed: () => void) {
  const observer = new MutationObserver(changed);
  observer.observe(document.body, {
    subtree: true,
    childList: true,
    attributeFilter: ["role", "aria-modal", "open", "data-state"],
  });
  return () => observer.disconnect();
}

/** {@link modalOpen}, drawn again when it changes. */
export function useModalOpen(): boolean {
  return useSyncExternalStore(subscribe, modalOpen);
}
