import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { api, errorMessage } from "../lib/api";
import { blockKey, documentMarkdown, pageTotal, PDF_PAGE_TOKENS, shortCount, tokenSavings, engineLabel, estimateTokens, jumpTarget, checkPosition, stepTarget, openChecks, pageTexts, placesWith, serialQueue, type Edits } from "../lib/logic";
import { ONE_PANE, paneLayout, type Widths } from "../lib/panes";
import { isTyping } from "../lib/tauri";
import { useFixSaver } from "../lib/useFixSaver";
import { useStoredFlag, useStoredNumber } from "../lib/useStoredFlag";
import type { BlockId, Doc, DocumentSummary, EngineChoice } from "../types";
import { ConversionSummary } from "./ConversionSummary";
import { CurrencyNotice } from "./CurrencyNotice";
import { FilesColumn, type LibraryProps } from "./FilesColumn";
import { ChevronIcon } from "./Icons";
import type { EditorHandle } from "./MarkdownEditor";
import { PagePane } from "./PagePane";
import { ResultPane, type View } from "./ResultPane";
import { Splitter } from "./Splitter";
import { Thumbnails } from "./Thumbnails";
import { TopBar } from "./TopBar";

type Tab = "files" | "page" | "md";

// Holding an arrow key asks for many pages; only the one being looked at matters.
const pageImages = serialQueue();

interface Props {
  summary: DocumentSummary;
  library: LibraryProps;
  settingsOpen: boolean;
  /** The engine chosen in Settings, once they are loaded. */
  engine?: EngineChoice;
  onEngine: (engine: EngineChoice) => void;
  onToggleSettings: () => void;
  onHome: () => void;
  onNotice: (kind: "error" | "info", text: string) => void;
}

/** One open document: files, original page and result. Remounted per document. */
export function Review({ summary, library, settingsOpen, engine, onEngine, onToggleSettings, onHome, onNotice }: Props) {
  const { id } = summary;
  const [doc, setDoc] = useState<Doc | null>(null);
  const [pageNo, setPageNo] = useState(1);
  const [selected, setSelected] = useState<BlockId | null>(null);
  const [edits, setEdits] = useState<Edits>({});
  const [layout, setLayout] = useState(false);
  const [view, setView] = useState<View>("md");
  const [tab, setTab] = useState<Tab>("md");
  const [copied, setCopied] = useState(false);
  const [reveal, setReveal] = useState(0);
  const [announced, setAnnounced] = useState("");
  const [showSummary, setShowSummary] = useState(false);
  const lastState = useRef(summary.state.state);
  const confirming = useRef(false);
  const [filesOpen, setFilesOpen] = useStoredFlag("pagemelt.files", true);
  const [thumbs, setThumbs] = useStoredFlag("pagemelt.thumbnails", true);
  const [pageOn, setPageOn] = useStoredFlag("pagemelt.page", true);
  const [resultOn, setResultOn] = useStoredFlag("pagemelt.result", true);
  const [filesWidth, setFilesWidth] = useStoredNumber("pagemelt.files.width");
  const [pageWidth, setPageWidth] = useStoredNumber("pagemelt.page.width");
  const main = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(() => window.innerWidth);
  useLayoutEffect(() => {
    const observer = new ResizeObserver(([entry]) => entry && setWidth(entry.contentRect.width));
    if (main.current) observer.observe(main.current);
    return () => observer.disconnect();
  }, []);
  // The one-pane layout has tabs instead, so nothing counts as hidden there.
  const narrow = width <= ONE_PANE;
  const resultShown = narrow || resultOn;
  // Storage saying both are hidden still shows the page.
  const pageShown = narrow || pageOn || !resultOn;
  const shownPanes = { files: filesOpen, page: pageShown, result: resultShown };
  const want: Widths = { files: filesWidth, page: pageWidth };
  const panes = paneLayout(width, want, shownPanes);
  const preview = (w: Partial<Widths>) => main.current?.style.setProperty("--cols", paneLayout(width, { ...want, ...w }, shownPanes).columns);
  /** Keeps a dragged width. The style is set too, as React skips a value it thinks unchanged. */
  const keep = (w: Partial<Widths>) => {
    preview(w);
    if (w.files !== undefined) setFilesWidth(w.files);
    if (w.page !== undefined) setPageWidth(w.page);
  };
  // Focus would be lost with the button pressed, so it moves to the one that undoes it.
  const focusSoon = (id: string) => window.setTimeout(() => document.getElementById(id)?.focus());
  const togglePage = () => {
    if (narrow) return;
    setPageOn(!pageShown);
    if (pageShown && !resultShown) setResultOn(true);
    focusSoon(pageShown ? "show-page" : "hide-page");
  };
  const toggleResult = () => {
    if (narrow) return;
    setResultOn(!resultShown);
    if (resultShown && !pageShown) setPageOn(true);
    focusSoon(resultShown ? "show-result" : "hide-result");
  };
  const [image, setImage] = useState<{ page: number; url: string | null }>({ page: 0, url: null });
  const editor = useRef<EditorHandle>(null);
  const copiedTimer = useRef(0);
  const ask = useRef<HTMLDialogElement>(null);
  const fail = (m: string) => onNotice("error", m);
  const { save, flush } = useFixSaver(id, fail);

  // Reload when the converter reports a step (more pages, a new state).
  const stateSig = JSON.stringify(summary.state);
  useEffect(() => {
    let live = true;
    api.document(id).then((d) => live && setDoc(d), (e) => live && fail(errorMessage(e)));
    return () => {
      live = false;
    };
    // `fail` only forwards to a callback that always reads the latest props.
  }, [id, stateSig]);

  // The summary opens by itself when a conversion watched here ends.
  useEffect(() => {
    const was = lastState.current;
    const now = summary.state.state;
    lastState.current = now;
    const running = (s: typeof now) => s === "waiting" || s === "converting";
    if (running(was) && !running(now)) {
      setShowSummary(true);
      setAnnounced("Conversion finished");
    }
  }, [summary.state.state]);

  // A failed page is missing from the document, so move by position, not by number.
  const at = Math.max(0, doc?.pages.findIndex((p) => p.number === pageNo) ?? 0);
  const page = doc?.pages[at];
  const shown = page?.number ?? pageNo;
  const pageCount = summary.pages;

  useEffect(() => {
    let live = true;
    if (!page) return;
    const cancel = pageImages(() =>
      api.pageImageUrl(id, page.number).then((url) => live && setImage({ page: page.number, url }), () => live && setImage({ page: page.number, url: null })),
    );
    return () => {
      live = false;
      cancel();
    };
  }, [id, page?.number]);
  const imageUrl = image.page === shown ? image.url : null;

  useEffect(() => () => window.clearTimeout(copiedTimer.current), []);

  const texts = useMemo(() => (page ? pageTexts(page, edits) : []), [page, edits]);
  const checksHere = page?.checks ?? [];
  const checks = doc ? openChecks(doc) : [];
  const selectedHere = selected && selected.page === shown ? selected.index : null;
  const activeIndex = checksHere.find((c) => c.block.index === selectedHere)?.block.index ?? checksHere[0]?.block.index;
  const check =
    activeIndex === undefined
      ? null
      : { index: activeIndex };
  // The check the card shows, else the selection on this page.
  const where = doc ? checkPosition(doc, { page: shown, index: check?.index ?? -1 }) : null;
  const position = !where?.total ? undefined : where.at ? `${where.at} of ${where.total}` : `${where.total} to check`;

  const edit = (index: number, markdown: string) => {
    if (!page) return;
    const block = { page: page.number, index };
    setEdits((e) => ({ ...e, [blockKey(block)]: markdown }));
    save(block, markdown);
  };
  const selectHere = (index: number) => page && setSelected({ page: page.number, index });
  const turn = (by: number) => {
    const target = doc?.pages[at + by];
    if (target) setPageNo(target.number);
  };

  /** Goes to a typed page number; returns the page now shown. */
  const jump = (input: string) => {
    const target = doc && jumpTarget(doc.pages.map((p) => p.number), input);
    if (target) setPageNo(target);
    return target || shown;
  };

  /** Selects a block and brings it into view on the page and in the Markdown. */
  const go = (from: Doc, target: BlockId, said = "") => {
    setPageNo(target.page);
    setSelected(target);
    setReveal((r) => r + 1);
    setView("md");
    setTab("md");
    // The check card lives in the result.
    setResultOn(true);
    const { at, total } = checkPosition(from, target);
    setAnnounced(`${said}${at ? `Check ${at} of ${total}` : "Block"}, page ${target.page}`);
  };

  const step = (by: 1 | -1) => {
    // Away from the selection, the search starts at the shown page.
    const target = doc && stepTarget(doc, selected?.page === shown ? selected : { page: shown, index: -1 }, by);
    if (doc && target) go(doc, target);
  };
  const next = () => step(1);
  const previous = () => step(-1);

  const review = () => {
    const target = doc && stepTarget(doc, null, 1);
    setShowSummary(false);
    if (doc && target) go(doc, target);
  };

  const confirm = async () => {
    // One at a time, so a second press cannot confirm a check nobody has seen.
    if (!doc || check === null || !page || confirming.current) return;
    confirming.current = true;
    const block = { page: page.number, index: check.index };
    try {
      await flush();
      await api.confirmCheck(id, block);
      const after = await api.document(id);
      setDoc(after);
      const target = openChecks(after).length > 0 ? stepTarget(after, block, 1) : null;
      if (target) go(after, target, "Confirmed. ");
      else setAnnounced("Confirmed. Nothing left to check");
    } catch (e) {
      fail(errorMessage(e));
    } finally {
      confirming.current = false;
    }
  };

  const resolveCurrency = async (replace: boolean) => {
    if (confirming.current) return;
    confirming.current = true;
    try {
      // Saved first, so the replacement lands on what was typed.
      await flush();
      const count = await (replace ? api.fixAll : api.confirmAll)(id, "currency_glyph");
      const after = await api.document(id);
      // Unsaved-text overrides would hide the replaced Markdown.
      setEdits({});
      setDoc(after);
      setAnnounced(`${replace ? "Replaced" : "Ignored"} ${count}`);
    } catch (e) {
      fail(errorMessage(e));
    } finally {
      confirming.current = false;
    }
  };

  const rerun = async () => {
    try {
      await api.rerun(id);
      setEdits({});
      setSelected(null);
      setDoc(await api.document(id));
      await library.onRefresh();
    } catch (e) {
      fail(errorMessage(e));
    }
  };

  /** Asks first when there are fixes or confirmed checks to lose. */
  const convertAgain = async () => {
    try {
      await flush();
      const edited = (await api.documents()).find((d) => d.id === id)?.edited;
      if (edited) ask.current?.showModal();
      else await rerun();
    } catch (e) {
      fail(errorMessage(e));
    }
  };

  const copy = async () => {
    if (!doc) return;
    try {
      await navigator.clipboard.writeText(documentMarkdown(doc, edits));
      setCopied(true);
      window.clearTimeout(copiedTimer.current);
      copiedTimer.current = window.setTimeout(() => setCopied(false), 1500);
    } catch (e) {
      fail(errorMessage(e));
    }
  };

  const exportDoc = async () => {
    try {
      await flush();
      const path = await api.export(id, view === "json" ? "Json" : "Markdown");
      if (path !== null) onNotice("info", `Saved ${path}`);
    } catch (e) {
      fail(errorMessage(e));
    }
  };

  // Keyboard: effects only to sync with the window, which is outside React.
  const first = () => void jump("1");
  const last = () => void jump(String(pageCount));
  const toggleFiles = () => setFilesOpen(!filesOpen);
  // Enter must not confirm a check whose card is hidden.
  const current = { next, previous, confirm, exportDoc, turn, first, last, toggleFiles, togglePage, toggleResult, showResult: () => setResultOn(true), hasCheck: check !== null && resultShown };
  const keys = useRef(current);
  keys.current = current;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // The confirmation dialog owns the keyboard while it is open.
      if (e.target instanceof Element && e.target.closest("dialog")) return;
      const k = keys.current;
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === "e") return e.preventDefault(), void k.exportDoc();
      // CodeMirror uses Ctrl+B for the cursor on macOS and marks it handled.
      if (mod && e.key.toLowerCase() === "b" && !e.defaultPrevented) return e.preventDefault(), k.toggleFiles();
      // By code: with Shift, e.key is "!" or "@" and varies by keyboard.
      if (mod && e.shiftKey && !e.repeat && e.code === "Digit1") return e.preventDefault(), k.togglePage();
      if (mod && e.shiftKey && !e.repeat && e.code === "Digit2") return e.preventDefault(), k.toggleResult();
      if (mod && e.key.toLowerCase() === "f") return e.preventDefault(), k.showResult(), setView("md"), setTab("md"), void window.setTimeout(() => editor.current?.openSearch());
      if (mod || e.altKey || isTyping(e.target)) return;
      const onControl = e.target instanceof HTMLElement && ["BUTTON", "A"].includes(e.target.tagName);
      if (e.key.toLowerCase() === "n") return e.shiftKey ? k.previous() : k.next();
      if (e.key === "Enter" && !e.repeat && k.hasCheck && !onControl) return void k.confirm();
      if (e.key === "ArrowLeft" || e.key === "PageUp") return e.preventDefault(), k.turn(-1);
      if (e.key === "ArrowRight" || e.key === "PageDown") return e.preventDefault(), k.turn(1);
      if (e.key === "Home") return e.preventDefault(), k.first();
      if (e.key === "End") return e.preventDefault(), k.last();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const currencyPlaces = doc ? placesWith(doc, "currency_glyph") : 0;

  const total = doc ? estimateTokens(documentMarkdown(doc, edits)) : 0;
  const savings = tokenSavings(total, doc ? doc.pages.length : 0);

  return (
    <>
      <TopBar fileName={summary.name} copied={copied} settingsOpen={settingsOpen} onNext={next} onPrevious={previous} position={position} onSummary={() => setShowSummary((s) => !s)} onRerun={convertAgain} onCopy={copy} onExport={exportDoc} onToggleSettings={onToggleSettings} onHome={onHome} engine={engine} onEngine={onEngine} />
      {engine && engine !== summary.engine && (
        <div className="banner" role="status">
          <span>Engine changed — Convert again to use {engineLabel(engine)}</span>
          <button type="button" className="outline" onClick={convertAgain}>Convert again</button>
        </div>
      )}
      {currencyPlaces > 0 && <CurrencyNotice places={currencyPlaces} onReplace={() => void resolveCurrency(true)} onIgnore={() => void resolveCurrency(false)} />}
      {showSummary && doc && <ConversionSummary doc={doc} summary={summary} onReview={review} onClose={() => setShowSummary(false)} />}
      <span className="sr" role="status">{announced}</span>
      <dialog ref={ask} className="ask" aria-labelledby="ask-text">
        <p id="ask-text">Convert again with {engineLabel(engine ?? summary.engine)}? Your edits to this document will be replaced.</p>
        <form method="dialog">
          <button className="outline">Cancel</button>
          <button type="button" className="solid" onClick={() => { ask.current?.close(); void rerun(); }}>Convert again</button>
        </form>
      </dialog>
      <div
        ref={main}
        className="main review"
        data-tab={tab}
        data-files={filesOpen ? "open" : "closed"}
        data-page={pageShown ? "open" : "hidden"}
        data-result={resultShown ? "open" : "hidden"}
        style={{ "--cols": panes.columns } as CSSProperties}
      >
        <FilesColumn {...library} selectedId={id} openCount={checks.length} open={filesOpen} onToggle={toggleFiles} onNext={next} beforeChange={flush} />
        {filesOpen && <Splitter className="split-files" label="Resize files" controls="files-pane" range={panes.files} onDrag={(files) => preview({ files })} onWidth={(files) => keep({ files })} />}
        {page ? (
          <PagePane
            page={page}
            pageCount={pageCount}
            imageUrl={imageUrl}
            selected={selectedHere}
            layout={layout}
            reveal={reveal}
            onLayout={setLayout}
            onSelect={selectHere}
            onPrev={at > 0 ? () => turn(-1) : undefined}
            onNext={doc && at < doc.pages.length - 1 ? () => turn(1) : undefined}
            onJump={jump}
            thumbs={thumbs}
            onThumbs={setThumbs}
            onHide={togglePage}
            thumbnails={doc ? <Thumbnails key={id} documentId={id} pages={doc.pages} current={at} onPick={setPageNo} /> : null}
          />
        ) : (
          <Waiting name="Original page" summary={summary} id="page-pane" className="page" />
        )}
        {!pageShown && (
          <div className="rail rail-page">
            <button id="show-page" type="button" className="outline fold" onClick={togglePage} aria-expanded={false} aria-controls="page-pane" aria-keyshortcuts="Control+Shift+1 Meta+Shift+1" title="Show original page (Ctrl or Cmd+Shift+1)">
              <ChevronIcon />
              <span>Show page</span>
            </button>
          </div>
        )}
        {pageShown && resultShown && <Splitter className="split-page" label="Resize original page and Markdown" controls="page-pane" range={panes.page} onDrag={(page) => preview({ page })} onWidth={(page) => keep({ page })} />}
        {page ? (
          <ResultPane
            page={page}
            texts={texts}
            total={doc ? pageTotal(doc) : page.number}
            view={view}
            onView={setView}
            selected={selectedHere}
            reveal={reveal}
            onReveal={(index) => doc && go(doc, { page: page.number, index })}
            onSelect={selectHere}
            onEdit={edit}
            imageUrl={imageUrl}
            check={check && { ...check, position: where?.at ? `Check ${position}` : null }}
            onConfirm={confirm}
            editor={editor}
            onHide={toggleResult}
          />
        ) : (
          <Waiting name="Result" summary={summary} id="result-pane" className="md" />
        )}
        {!resultShown && (
          <div className="rail rail-md">
            <button id="show-result" type="button" className="outline fold" onClick={toggleResult} aria-expanded={false} aria-controls="result-pane" aria-keyshortcuts="Control+Shift+2 Meta+Shift+2" title="Show Markdown (Ctrl or Cmd+Shift+2)">
              <ChevronIcon />
              <span>Show Markdown</span>
            </button>
          </div>
        )}
      </div>
      <footer className="foot">
        <span>Page {shown} of {pageCount}</span>
        <span title={`Estimate: Markdown about ${total.toLocaleString()} tokens; the PDF given to a model about ${savings.pdf.toLocaleString()} (text plus ${PDF_PAGE_TOKENS.toLocaleString()} per page image)`}>
          About {shortCount(total)} tokens · ≈{shortCount(savings.pdf)} as PDF · <strong className="saved">{savings.percent}% fewer</strong>
        </span>
        <span>Engine: {engineLabel(summary.engine)}{page ? ` · this page: ${page.source === "ocr" ? "OCR" : "text layer"}` : ""}</span>
        <span style={{ flex: 1 }} />
        <span style={{ display: "flex", alignItems: "center", gap: 8 }}><span className="dotok" />On this computer</span>
      </footer>
      <div className="tabs" role="group" aria-label="View">
        {(["files", "page", "md"] as const).map((t) => (
          <button key={t} type="button" aria-pressed={tab === t} onClick={() => setTab(t)}>{t === "files" ? "Files" : t === "page" ? "Page" : "Markdown"}</button>
        ))}
      </div>
    </>
  );
}

/** Shown while no page of this document is ready yet, or when it failed before page 1. */
function Waiting({ name, summary, id, className }: { name: string; summary: DocumentSummary; id: string; className: string }) {
  const s = summary.state;
  return (
    <section id={id} className={`pane ${className}`} aria-label={name}>
      <p className="empty-note" style={{ marginLeft: 0 }}>
        {s.state === "failed" ? `This file could not be converted: ${s.reason}` : "Waiting for the first page."}
      </p>
    </section>
  );
}
