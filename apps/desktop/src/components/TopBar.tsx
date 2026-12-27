import { Logo, SettingsIcon } from "./Icons";

interface Props {
  fileName?: string;
  copied?: boolean;
  settingsOpen: boolean;
  onNext?: () => void;
  onRerun?: () => void;
  onCopy?: () => void;
  onExport?: () => void;
  onToggleSettings: () => void;
}

export function TopBar({ fileName, copied, settingsOpen, onNext, onRerun, onCopy, onExport, onToggleSettings }: Props) {
  return (
    <header className="top">
      <div className="brand desk"><Logo />Pagemelt</div>
      {fileName === undefined ? (
        <span style={{ flex: 1 }} />
      ) : (
        <>
          <span className="fname" title={fileName}>{fileName}</span>
          <button type="button" onClick={onNext} aria-keyshortcuts="N" title="Next to check (N)">Next to check</button>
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
