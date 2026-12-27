import { chooseFolder } from "../lib/api";
import type { EngineChoice, Language, Settings, Theme } from "../types";

const THEMES: Theme[] = ["System", "Light", "Dark"];
// "Auto" uses the text layer or the default OCR; the others download their pack on first use.
const LANGUAGES: Language[] = ["Auto", "English", "Chinese", "Japanese", "Hindi", "Gujarati"];
const ENGINES: [EngineChoice, string][] = [
  ["Auto", "Auto"],
  ["TextLayerOnly", "Text layer only"],
  ["OcrEveryPage", "OCR every page"],
];
// Maker and licence are shown with every choice (docs/PLAN.md, "Engine picker").
const LITEPARSE = "LiteParse by LlamaIndex, Apache-2.0";
const PADDLE = "PP-OCRv6 and PP-StructureV3 by PaddlePaddle, Apache-2.0";
const ENGINE_NOTES: Record<EngineChoice, string> = {
  Auto: `Text layer when it is good, OCR otherwise. ${LITEPARSE}; ${PADDLE}.`,
  TextLayerOnly: `Never runs OCR; pages without readable text are flagged. ${LITEPARSE}.`,
  OcrEveryPage: `Reads every page from its image. ${PADDLE}.`,
};

export function SettingsPanel({ settings, onChange }: { settings: Settings; onChange: (s: Settings) => void }) {
  const pickFolder = async () => {
    const folder = await chooseFolder();
    if (typeof folder === "string") onChange({ ...settings, save_folder: folder });
  };
  return (
    <div className="settings" role="dialog" aria-label="Settings">
      <strong style={{ fontWeight: 600 }}>Appearance</strong>
      <div role="group" aria-label="Theme" style={{ display: "grid", gridTemplateColumns: "repeat(3,minmax(0,1fr))", gap: 4 }}>
        {THEMES.map((t) => (
          <button key={t} type="button" aria-pressed={settings.theme === t} onClick={() => onChange({ ...settings, theme: t })}>{t}</button>
        ))}
      </div>
      <div className="row" style={{ borderTop: "1px solid var(--line)", paddingTop: 12 }}>
        <span>Save to</span>
        <button type="button" className="outline" onClick={pickFolder} title={settings.save_folder} aria-label={`Save to ${settings.save_folder}. Change folder`} style={{ minWidth: 0, maxWidth: 170 }}>
          <span className="path">{settings.save_folder}</span>
        </button>
      </div>
      <div className="row">
        <label htmlFor="language">Language</label>
        <select id="language" value={settings.language} onChange={(e) => onChange({ ...settings, language: LANGUAGES.find((l) => l === e.target.value) ?? "Auto" })}>
          {LANGUAGES.map((l) => <option key={l}>{l}</option>)}
        </select>
      </div>
      <details className="advanced">
        <summary>Advanced</summary>
        <div className="row">
          <label htmlFor="engine">Engine</label>
          <select id="engine" aria-describedby="engine-note" value={settings.engine} onChange={(e) => onChange({ ...settings, engine: ENGINES.find(([v]) => v === e.target.value)?.[0] ?? "Auto" })}>
            {ENGINES.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
          </select>
        </div>
        <p id="engine-note" className="note">{ENGINE_NOTES[settings.engine]}</p>
        <p className="note">Applies to files you add from now on.</p>
      </details>
    </div>
  );
}
