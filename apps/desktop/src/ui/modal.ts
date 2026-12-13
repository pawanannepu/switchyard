// Whether a dialog is open. The page behind one doesn't react: not to its
// shortcuts, and not to the menu bar.

import { create } from "zustand";

export const useModal = create<{ open: number }>(() => ({ open: 0 }));

/** Say that a dialog opened; returns what to call when it closes. */
export function dialogOpened(): () => void {
  useModal.setState((s) => ({ open: s.open + 1 }));
  return () => {
    useModal.setState((s) => ({ open: s.open - 1 }));
  };
}

export function isDialogOpen(): boolean {
  return useModal.getState().open > 0;
}
