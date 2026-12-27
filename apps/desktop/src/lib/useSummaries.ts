import { useCallback, useEffect, useState } from "react";
import { events } from "../bindings";
import type { DocumentSummary } from "../types";
import { api } from "./api";
import { unlistenAll } from "./tauri";

/** The files list, kept current by `job-progress` events. */
export function useSummaries(): [DocumentSummary[], () => Promise<void>] {
  const [summaries, setSummaries] = useState<DocumentSummary[]>([]);
  const refresh = useCallback(async () => setSummaries(await api.documents()), []);

  useEffect(() => {
    void refresh();
    return unlistenAll(
      events.jobProgress.listen(({ payload }) => {
        setSummaries((list) => list.map((s) => (s.id === payload.id ? { ...s, state: payload.state } : s)));
        // Page strips and counts come with the summary, so reload when a step is final,
        // and once when the page count becomes known.
        if (payload.state.state !== "converting" || payload.state.done === 0) void refresh();
      }),
    );
  }, [refresh]);

  return [summaries, refresh];
}
