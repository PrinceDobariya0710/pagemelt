import { useEffect, useRef, useState } from "react";
import { tauriEvents } from "./bindings";
import { Empty } from "./components/Empty";
import { Review } from "./components/Review";
import { SettingsPanel } from "./components/SettingsPanel";
import { TopBar } from "./components/TopBar";
import { api, choosePdfs, errorMessage } from "./lib/api";
import { isTyping, unlistenAll } from "./lib/tauri";
import { useSummaries } from "./lib/useSummaries";
import type { DocumentId, Settings } from "./types";

interface Notice {
  kind: "error" | "info";
  text: string;
}

export function App() {
  const [summaries, refresh] = useSummaries();
  const [settings, setSettings] = useState<Settings | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [picked, setPicked] = useState<DocumentId | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [dragging, setDragging] = useState(false);

  const fail = (e: unknown) => setNotice({ kind: "error", text: errorMessage(e) });

  useEffect(() => {
    api.settings().then(setSettings, fail);
  }, []);

  const add = async (paths: string[]) => {
    if (paths.length === 0) return;
    try {
      const added = await api.addFiles(paths);
      await refresh();
      if (added[0]) setPicked(added[0].id);
      setNotice(null);
    } catch (e) {
      fail(e);
    }
  };
  const choose = async () => {
    try {
      await add(await choosePdfs());
    } catch (e) {
      fail(e);
    }
  };

  const saveSettings = (s: Settings) => {
    setSettings(s);
    api.saveSettings(s).catch(fail);
  };

  // Files dropped on the window arrive as Tauri events with real paths.
  const addRef = useRef(add);
  addRef.current = add;
  useEffect(
    () =>
      unlistenAll(
        tauriEvents.dragEnter.listen(() => setDragging(true)),
        tauriEvents.dragLeave.listen(() => setDragging(false)),
        tauriEvents.dragDrop.listen(({ payload }) => {
          setDragging(false);
          void addRef.current(payload.paths);
        }),
      ),
    [],
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setSettingsOpen(false);
      if (e.key.toLowerCase() === "o" && !e.metaKey && !e.ctrlKey && !e.altKey && !isTyping(e.target)) void choose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const current = summaries.find((s) => s.id === picked) ?? summaries[0];
  const theme = settings?.theme === "Light" ? "light" : settings?.theme === "Dark" ? "dark" : undefined;
  const toggleSettings = () => setSettingsOpen((o) => !o);

  return (
    <div className="pm" data-theme={theme}>
      <div className="shell">
        {notice && (
          <div className="banner" role={notice.kind === "error" ? "alert" : "status"}>
            <span>{notice.text}</span>
            <button type="button" onClick={() => setNotice(null)}>Dismiss</button>
          </div>
        )}
        {settings && settingsOpen && <SettingsPanel settings={settings} onChange={saveSettings} />}
        {current ? (
          <Review
            key={current.id}
            summary={current}
            summaries={summaries}
            settingsOpen={settingsOpen}
            engine={settings?.engine}
            onRefresh={refresh}
            onPick={setPicked}
            onAdd={choose}
            onToggleSettings={toggleSettings}
            onNotice={(kind, text) => setNotice({ kind, text })}
          />
        ) : (
          <>
            <TopBar settingsOpen={settingsOpen} onToggleSettings={toggleSettings} />
            <Empty onChoose={choose} />
          </>
        )}
        {dragging && <div className="drop" aria-hidden="true">Drop PDFs to add them</div>}
      </div>
    </div>
  );
}
