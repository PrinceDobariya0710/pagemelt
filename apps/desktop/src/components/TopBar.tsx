import { ENGINES } from "../lib/logic";
import type { EngineChoice } from "../types";
import { Logo, SettingsIcon } from "./Icons";

interface Props {
  fileName?: string;
  copied?: boolean;
  settingsOpen: boolean;
  onNext?: () => void;
  onPrevious?: () => void;
  /** "3 of 6"; absent when nothing is left to check. */
  position?: string;
  onSummary?: () => void;
  onRerun?: () => void;
  onCopy?: () => void;
  onExport?: () => void;
  onToggleSettings: () => void;
  /** Back to the start screen, to add new files. */
  onHome?: () => void;
  /** The engine chosen in Settings, once loaded; the picker is the same setting. */
  engine?: EngineChoice;
  onEngine?: (engine: EngineChoice) => void;
}

function EnginePicker({ engine, onEngine }: { engine: EngineChoice; onEngine: (e: EngineChoice) => void }) {
  return (
    <select
      className="engine-pick"
      aria-label="Engine"
      title="Engine for new conversions; use Convert again to apply it to this document"
      value={engine}
      onChange={(e) => onEngine(ENGINES.find(([v]) => v === e.target.value)?.[0] ?? "Auto")}
    >
      {ENGINES.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
    </select>
  );
}

export function TopBar({ fileName, copied, settingsOpen, onNext, onPrevious, position, onSummary, onRerun, onCopy, onExport, onToggleSettings, onHome, engine, onEngine }: Props) {
  const picker = engine && onEngine ? <EnginePicker engine={engine} onEngine={onEngine} /> : null;
  return (
    <header className="top">
      <button type="button" className="brand desk" onClick={onHome} title="Home: add new files">
        <Logo />
        Pagemelt
      </button>
      {fileName === undefined ? (
        <>
          <span style={{ flex: 1 }} />
          {picker}
        </>
      ) : (
        <>
          <span className="fname" title={fileName}>{fileName}</span>
          <button type="button" className="outline" onClick={onSummary} title="Conversion summary">Summary</button>
          {position && (
            <>
              <button type="button" onClick={onPrevious} aria-label="Previous check" aria-keyshortcuts="Shift+N" title="Previous check (Shift+N)">&#8249;</button>
              <span className="position">{position}</span>
            </>
          )}
          <button type="button" onClick={onNext} aria-keyshortcuts="N" title="Next to check (N)">Next to check</button>
          {picker}
          <button type="button" className="outline" onClick={onRerun} title="Convert this document again with the engine chosen in Settings">Convert again</button>
          <button type="button" className="outline wide" onClick={onCopy} title="Copy the Markdown">{copied ? "Copied" : "Copy"}</button>
          <button type="button" className="solid" onClick={onExport} aria-keyshortcuts="Control+E Meta+E" title="Export as Markdown, or JSON from the JSON view (Ctrl or Cmd+E)">Export</button>
        </>
      )}
      <button type="button" onClick={onToggleSettings} aria-pressed={settingsOpen} aria-label="Settings" style={{ minWidth: 32, padding: "0 8px" }}>
        <SettingsIcon />
      </button>
    </header>
  );
}
