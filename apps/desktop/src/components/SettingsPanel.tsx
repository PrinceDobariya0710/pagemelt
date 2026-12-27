import { useEffect, useState } from "react";
import { api, chooseFolder } from "../lib/api";
import type { EngineChoice, LanguageInfo, Settings, Support, Theme } from "../types";

const THEMES: Theme[] = ["System", "Light", "Dark"];
const LANGUAGE_GROUPS: [Support, string][] = [
  ["Tested", "Tested"],
  ["Experimental", "Experimental"],
  ["NeedsPack", "Needs a language pack (coming soon)"],
];
const ENGINES: [EngineChoice, string][] = [
  ["Auto", "Auto"],
  ["TextLayerOnly", "Text layer only"],
  ["OcrEveryPage", "OCR every page"],
  ["Chandra", "Chandra (your own server)"],
  ["Indra", "Indra OCR (multilingual)"],
  ["IndraTiny", "Indra Tiny (Latin)"],
];
// Maker and licence are shown with every choice (docs/PLAN.md, "Engine picker").
const CHANDRA_LICENSE = "https://github.com/datalab-to/chandra/blob/master/MODEL_LICENSE";
const INDRA_LICENSE = "https://github.com/datalab-to/indra/blob/main/LICENSE";
const LITEPARSE = "LiteParse by LlamaIndex, Apache-2.0";
const PADDLE = "PP-OCRv6 and PP-StructureV3 by PaddlePaddle, Apache-2.0";
const ENGINE_NOTES: Record<EngineChoice, string> = {
  Auto: `Text layer when it is good, OCR otherwise. ${LITEPARSE}; ${PADDLE}.`,
  TextLayerOnly: `Never runs OCR; pages without readable text are flagged. ${LITEPARSE}.`,
  OcrEveryPage: `Reads every page from its image. ${PADDLE}.`,
  Chandra: "Chandra by Datalab. Code: Apache-2.0; model weights: modified OpenRAIL-M.",
  Indra: "Indra OCR by Datalab. Model weights: modified OpenRAIL-M; downloads on request.",
  IndraTiny: "Indra Tiny by Datalab. Apache-2.0; downloads on request.",
};

export function SettingsPanel({ settings, onChange }: { settings: Settings; onChange: (s: Settings) => void }) {
  const [languages, setLanguages] = useState<LanguageInfo[]>([]);
  const [downloadingIndra, setDownloadingIndra] = useState(false);
  const [indraReady, setIndraReady] = useState(false);
  useEffect(() => {
    void api.languages().then(setLanguages);
  }, []);
  const pickFolder = async () => {
    const folder = await chooseFolder();
    if (typeof folder === "string") onChange({ ...settings, save_folder: folder });
  };
  const downloadIndra = async () => {
    setDownloadingIndra(true);
    setIndraReady(false);
    try {
      await api.downloadIndra(settings.engine);
      setIndraReady(true);
    } finally {
      setDownloadingIndra(false);
    }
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
        <select id="language" value={settings.language} onChange={(e) => onChange({ ...settings, language: e.target.value })}>
          {LANGUAGE_GROUPS.map(([support, label]) => (
            <optgroup key={support} label={label}>
              {languages.filter((l) => l.support === support).map((l) => (
                <option key={l.name} value={l.name} disabled={support === "NeedsPack"}>{l.name}</option>
              ))}
            </optgroup>
          ))}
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
        {settings.engine === "Chandra" && (
          <>
            <p className="note">
              You run the Chandra server yourself; Pagemelt does not include or download it. It reads every page.
              Weights are free for research, personal use and organisations under $2M in revenue and funding, and not for products competing with Datalab.{" "}
              <button type="button" className="link" title={CHANDRA_LICENSE} onClick={() => void api.openLink(CHANDRA_LICENSE)}>Read the licence</button>
            </p>
            <label htmlFor="chandra-endpoint">Server address (this computer only)</label>
            <input id="chandra-endpoint" type="url" spellCheck={false} value={settings.chandra_endpoint} onChange={(e) => onChange({ ...settings, chandra_endpoint: e.target.value })} />
          </>
        )}
        {(settings.engine === "Indra" || settings.engine === "IndraTiny") && (
          <>
            <p className="note">
              Optional models are stored on this computer and downloaded only when you ask.{" "}
              <button type="button" className="link" title={INDRA_LICENSE} onClick={() => void api.openLink(INDRA_LICENSE)}>Read the model licence</button>
            </p>
            <button type="button" className="outline" disabled={downloadingIndra} onClick={() => void downloadIndra()}>
              {downloadingIndra ? "Downloading…" : indraReady ? "Models ready" : "Download models"}
            </button>
          </>
        )}
        <p className="note">Applies to files you add from now on.</p>
      </details>
    </div>
  );
}
