import { MeltingPage } from "./Icons";

const mac = navigator.userAgent.includes("Mac");

export function Empty({ onChoose, onPaste }: { onChoose: () => void; onPaste: () => void }) {
  return (
    <main className="empty">
      <MeltingPage />
      <div>
        <h1>Drop a PDF to begin</h1>
        <p>Drag it here, choose it, or paste a file you copied. It is converted on this computer. Nothing is uploaded.</p>
      </div>
      <div className="empty-actions">
        <button type="button" className="solid" onClick={onChoose} aria-keyshortcuts="O">Choose files</button>
        <button type="button" className="outline" onClick={onPaste} aria-keyshortcuts={mac ? "Meta+V" : "Control+V"}>Paste ({mac ? "⌘V" : "Ctrl+V"})</button>
      </div>
    </main>
  );
}
