// Which work dialog is open (spec 0007).

import { create } from "zustand";

interface DialogState {
  addProject: boolean;
  newTask: { projectId: string | null; prompt?: string; templateId?: string } | null;
}

export const useWorkDialogs = create<DialogState>(() => ({ addProject: false, newTask: null }));

export function openAddProject(): void {
  useWorkDialogs.setState({ addProject: true });
}

export function closeAddProject(): void {
  useWorkDialogs.setState({ addProject: false });
}

export function openNewTask(projectId: string | null = null, prompt?: string, templateId?: string): void {
  useWorkDialogs.setState({
    newTask: {
      projectId,
      ...(prompt === undefined ? {} : { prompt }),
      ...(templateId === undefined ? {} : { templateId }),
    },
  });
}

export function closeNewTask(): void {
  useWorkDialogs.setState({ newTask: null });
}
