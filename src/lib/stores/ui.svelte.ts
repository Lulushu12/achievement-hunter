// In-app toasts and the promise-based confirm dialog.
import type { Snippet } from "svelte";

export interface AppToast {
  id: number;
  kind: "info" | "success" | "error" | "unlock";
  title: string;
  body?: string;
  icon?: string | null;
  href?: string;
  timeout: number;
}

let nextId = 1;

export const toasts = $state<AppToast[]>([]);

export function toast(t: Omit<AppToast, "id" | "timeout"> & { timeout?: number }) {
  const item: AppToast = { timeout: t.kind === "error" ? 7000 : 4000, ...t, id: nextId++ };
  toasts.push(item);
  if (toasts.length > 5) toasts.splice(0, toasts.length - 5);
  if (item.timeout > 0) setTimeout(() => dismissToast(item.id), item.timeout);
}

export const notify = {
  ok: (title: string, body?: string) => toast({ kind: "success", title, body }),
  info: (title: string, body?: string) => toast({ kind: "info", title, body }),
  error: (title: string, body?: string) => toast({ kind: "error", title, body }),
};

export function dismissToast(id: number) {
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
}

export interface ConfirmRequest {
  title: string;
  message: string;
  confirmLabel?: string;
  danger?: boolean;
  detail?: Snippet;
  resolve: (ok: boolean) => void;
}

export type MenuItem =
  | {
      label: string;
      icon?: string;
      onclick: () => void;
      danger?: boolean;
      checked?: boolean;
      color?: string;
      disabled?: boolean;
      keepOpen?: boolean;
    }
  | { separator: true }
  | { header: string };

export const menuState = $state<{ current: { x: number; y: number; items: MenuItem[] } | null }>({ current: null });

export function openMenu(e: MouseEvent | { x: number; y: number }, items: MenuItem[]) {
  if ("preventDefault" in e) {
    e.preventDefault();
    e.stopPropagation();
  }
  let x = "clientX" in e ? e.clientX : e.x;
  let y = "clientY" in e ? e.clientY : e.y;
  // Keyboard-invoked context menus report 0,0 — anchor to the focused element instead.
  if ("clientX" in e && x === 0 && y === 0 && e.currentTarget instanceof HTMLElement) {
    const r = e.currentTarget.getBoundingClientRect();
    x = r.left + 12;
    y = r.top + 12;
  }
  menuState.current = { x, y, items };
}

export function menuFromButton(e: MouseEvent, items: MenuItem[]) {
  e.preventDefault();
  e.stopPropagation();
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  menuState.current = { x: r.left, y: r.bottom + 4, items };
}

export const confirmState = $state<{ current: ConfirmRequest | null }>({ current: null });

export function confirmDialog(opts: Omit<ConfirmRequest, "resolve">): Promise<boolean> {
  return new Promise((resolve) => {
    confirmState.current?.resolve(false);
    confirmState.current = { ...opts, resolve };
  });
}
