import { useEffect, useRef, useState } from "react";
import { tauriEvents } from "./bindings";
import { Empty } from "./components/Empty";
import { FilesColumn, type LibraryProps } from "./components/FilesColumn";
import { Review } from "./components/Review";
import { SettingsPanel } from "./components/SettingsPanel";
import { TopBar } from "./components/TopBar";
import { api, choosePdfs, errorMessage } from "./lib/api";
import { cssPoint, DEFAULT_FOLDER, folderAt, openDocument } from "./lib/library";
import { isTyping, unlistenAll } from "./lib/tauri";
import { useSummaries } from "./lib/useSummaries";
import type { DocumentId, EngineChoice, FolderId, Settings } from "./types";

const droppedOn = (position: { x: number; y: number }): FolderId | null => {
  const { x, y } = cssPoint(position, navigator.userAgent, window.devicePixelRatio);
  return folderAt(x, y);
};

interface Notice {
  kind: "error" | "info";
  text: string;
}

export function App() {
  const [summaries, folders, refresh] = useSummaries();
  const [folder, setFolder] = useState<FolderId>(DEFAULT_FOLDER);
  const [dropTarget, setDropTarget] = useState<FolderId | null>(null);
  const focusNext = useRef<string | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [picked, setPicked] = useState<DocumentId | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [dragging, setDragging] = useState(false);
  // The start screen, shown beside the library even when documents exist.
  const [home, setHome] = useState(false);

  const fail = (e: unknown) => setNotice({ kind: "error", text: errorMessage(e) });

  useEffect(() => {
    api.settings().then(setSettings, fail);
  }, []);

  /** New files go to the folder being viewed, or the one they were dropped onto. */
  const add = async (paths: string[], into: FolderId = folder) => {
    if (paths.length === 0) return;
    try {
      const added = await api.addFiles(paths, into);
      await refresh();
      if (added[0]) {
        setFolder(into);
        setPicked(added[0].id);
        setHome(false);
      }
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

  /** Files copied in Finder or Explorer; nothing happens when there are none. */
  const paste = async () => {
    try {
      await add(await api.pasteFiles());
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
        tauriEvents.dragOver.listen(({ payload }) => setDropTarget(droppedOn(payload.position))),
        tauriEvents.dragLeave.listen(() => {
          setDragging(false);
          setDropTarget(null);
        }),
        tauriEvents.dragDrop.listen(({ payload }) => {
          setDragging(false);
          setDropTarget(null);
          void addRef.current(payload.paths, droppedOn(payload.position) ?? undefined);
        }),
      ),
    [],
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof Element && e.target.closest("dialog")) return;
      if (e.key === "Escape") setSettingsOpen(false);
      if (e.key.toLowerCase() === "o" && !e.metaKey && !e.ctrlKey && !e.altKey && !isTyping(e.target)) void choose();
      if (e.key.toLowerCase() === "v" && (e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && !e.repeat && !isTyping(e.target)) void paste();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const current = home ? undefined : openDocument(summaries, picked, folder);
  const theme = settings?.theme === "Light" ? "light" : settings?.theme === "Dark" ? "dark" : undefined;
  const toggleSettings = () => setSettingsOpen((o) => !o);
  /** The top bar's picker; Indra without its models opens Settings, where they download. */
  const chooseEngine = (engine: EngineChoice) => {
    if (!settings) return;
    saveSettings({ ...settings, engine });
    if (engine === "Indra" || engine === "IndraTiny") {
      api.indraStatus(engine).then((s) => !s.installed && setSettingsOpen(true), fail);
    }
  };

  const library: LibraryProps = {
    summaries,
    folders,
    folder,
    dropTarget,
    focusNext,
    onFolder: (id) => {
      // Looking into a folder does not change the open document.
      if (current) setPicked(current.id);
      setFolder(id);
    },
    onPick: (id) => {
      setHome(false);
      setPicked(id);
    },
    onAdd: choose,
    onRefresh: refresh,
    onError: (text) => setNotice({ kind: "error", text }),
  };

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
            library={library}
            settingsOpen={settingsOpen}
            engine={settings?.engine}
            onEngine={chooseEngine}
            onToggleSettings={toggleSettings}
            onHome={() => setHome(true)}
            onNotice={(kind, text) => setNotice({ kind, text })}
          />
        ) : (
          <>
            <TopBar settingsOpen={settingsOpen} onToggleSettings={toggleSettings} onHome={() => setHome(true)} engine={settings?.engine} onEngine={chooseEngine} />
            {folders.length > 1 || summaries.length > 0 ? (
              <div className="main" data-tab="page">
                <FilesColumn {...library} selectedId={null} openCount={0} open onToggle={() => {}} />
                <Empty onChoose={choose} onPaste={() => void paste()} />
              </div>
            ) : (
              <Empty onChoose={choose} onPaste={() => void paste()} />
            )}
          </>
        )}
        {dragging && <div className="drop" aria-hidden="true">Drop PDFs to add them</div>}
      </div>
    </div>
  );
}
