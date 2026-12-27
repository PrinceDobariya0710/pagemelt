import { useCallback, useEffect, useRef } from "react";
import type { AppError, BlockId, DocumentId } from "../types";
import { blockKey } from "./logic";
import { api, errorMessage } from "./api";

const DELAY_MS = 400;

interface Pending {
  timer: number;
  block: BlockId;
  markdown: string;
}

/** Saves edits a moment after typing stops. `flush` saves everything waiting, now. */
export function useFixSaver(id: DocumentId, onError: (message: string) => void) {
  const pending = useRef(new Map<string, Pending>());
  const fail = useRef(onError);
  fail.current = onError;

  const send = useCallback(
    async (p: Pending) => {
      try {
        await api.saveFix(id, p.block, p.markdown);
      } catch (e) {
        // Edits still pending when their document is deleted have nowhere to go.
        if ((e as Partial<AppError>)?.kind !== "NotFound") fail.current(errorMessage(e));
      }
    },
    [id],
  );

  const flush = useCallback(async () => {
    const all = [...pending.current.values()];
    pending.current.clear();
    for (const p of all) window.clearTimeout(p.timer);
    await Promise.all(all.map(send));
  }, [send]);

  const save = useCallback(
    (block: BlockId, markdown: string) => {
      const key = blockKey(block);
      const old = pending.current.get(key);
      if (old) window.clearTimeout(old.timer);
      const timer = window.setTimeout(() => {
        pending.current.delete(key);
        void send({ timer, block, markdown });
      }, DELAY_MS);
      pending.current.set(key, { timer, block, markdown });
    },
    [send],
  );

  // Leaving the document must not lose the last keystrokes.
  useEffect(() => () => void flush(), [flush]);

  return { save, flush };
}
