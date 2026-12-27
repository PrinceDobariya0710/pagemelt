import { MeltingPage } from "./Icons";

export function Empty({ onChoose }: { onChoose: () => void }) {
  return (
    <main className="empty">
      <MeltingPage />
      <div>
        <h1>Drop a PDF to begin</h1>
        <p>It is converted on this computer. Nothing is uploaded.</p>
      </div>
      <button type="button" className="solid" onClick={onChoose} aria-keyshortcuts="O" style={{ height: 40, padding: "0 20px" }}>Choose files</button>
    </main>
  );
}
