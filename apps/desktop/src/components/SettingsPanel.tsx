import { chooseFolder } from "../lib/api";
import type { Language, Settings, Theme } from "../types";

const THEMES: Theme[] = ["System", "Light", "Dark"];
// "Auto" uses the text layer or the default OCR; the others download their pack on first use.
const LANGUAGES: Language[] = ["Auto", "English", "Chinese", "Japanese", "Hindi", "Gujarati"];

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
    </div>
  );
}
