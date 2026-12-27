import type { UnlistenFn } from "@tauri-apps/api/event";

/**
 * Unsubscribes from Tauri events, also those whose `listen` has not resolved yet,
 * so an effect that unmounts early never leaks a listener.
 */
export const unlistenAll =
  (...pending: Promise<UnlistenFn>[]) =>
  () => {
    for (const p of pending) void p.then((off) => off());
  };

/** True when a key press is going into a field, where single-letter shortcuts must not fire. */
export function isTyping(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
}
