import { useState } from "react";

/** A view toggle remembered on this computer. Storage that refuses only loses the memory. */
export function useStoredFlag(key: string, initial: boolean): [boolean, (on: boolean) => void] {
  const [on, setOn] = useState(() => {
    try {
      const saved = localStorage.getItem(key);
      return saved === null ? initial : saved === "1";
    } catch {
      return initial;
    }
  });
  const set = (next: boolean) => {
    setOn(next);
    try {
      localStorage.setItem(key, next ? "1" : "0");
    } catch {
      // Still applies to this window.
    }
  };
  return [on, set];
}

/** A width remembered on this computer; 0 (or nothing usable) means the default. */
export function useStoredNumber(key: string): [number, (n: number) => void] {
  const [value, setValue] = useState(() => {
    try {
      const saved = Number(localStorage.getItem(key));
      return Number.isFinite(saved) && saved > 0 ? saved : 0;
    } catch {
      return 0;
    }
  });
  const set = (next: number) => {
    setValue(next);
    try {
      localStorage.setItem(key, String(next));
    } catch {
      // Still applies to this window.
    }
  };
  return [value, set];
}
