import { create } from "zustand";

interface DiagnosticsState {
  /** The export dialog is open. */
  open: boolean;
  /** What opened it, so focus can go back there (AC-15). */
  opener: HTMLElement | null;
  /** Bumped when asked to open while already open: the dialog focuses itself. */
  focusTick: number;
}

export const useDiagnosticsStore = create<DiagnosticsState>(() => ({ open: false, opener: null, focusTick: 0 }));

/** Open the export dialog, or focus it if it's already open (AC-10). */
export function openExport(opener: HTMLElement | null = null): void {
  const state = useDiagnosticsStore.getState();
  if (state.open) {
    useDiagnosticsStore.setState({ focusTick: state.focusTick + 1 });
    return;
  }
  const fallback = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  useDiagnosticsStore.setState({ open: true, opener: opener ?? fallback });
}

export function closeExport(): void {
  const { opener } = useDiagnosticsStore.getState();
  useDiagnosticsStore.setState({ open: false, opener: null });
  opener?.focus();
}
