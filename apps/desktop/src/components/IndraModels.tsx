import { useEffect, useState } from "react";
import { events } from "../bindings";
import { api, errorMessage } from "../lib/api";
import { unlistenAll } from "../lib/tauri";
import type { EngineChoice } from "../types";

// With "www": there are several companies called Datalab.
const DATALAB = "https://www.datalab.to";
// The licence files of the pinned revisions that are downloaded.
const LICENSES = {
  Indra: {
    url: "https://huggingface.co/datalab-to/indra-ocr/blob/b49cce01a91d933d64b99554725185ae77b0a3ed/LICENSE",
    terms: "Weights are free for research, personal use and organisations under $5M in revenue and funding, and not for products competing with Datalab. Companies above either limit may use them for personal use or research only. The use restrictions in Attachment A of the licence apply to you.",
  },
  IndraTiny: {
    url: "https://huggingface.co/datalab-to/indra-tiny/blob/2b41efa372d795ef8e30eb1e44d3e23600dce3bf/LICENSE",
    terms: "Weights are under Apache-2.0.",
  },
};

/** Licence, state and the download button of one Indra model set. */
export function IndraModels({ engine }: { engine: Extract<EngineChoice, "Indra" | "IndraTiny"> }) {
  const [installed, setInstalled] = useState<boolean | null>(null);
  const [megabytes, setMegabytes] = useState(0);
  const [percent, setPercent] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api.indraStatus(engine).then(
      (s) => {
        setInstalled(s.installed);
        setMegabytes(Math.ceil(s.bytes / 1e6));
      },
      (e) => setError(errorMessage(e)),
    );
    return unlistenAll(
      events.indraDownload.listen(({ payload }) => {
        if (payload.engine === engine) setPercent(payload.percent);
      }),
    );
  }, [engine]);
  const download = async () => {
    setError(null);
    setPercent(0);
    try {
      await api.downloadIndra(engine);
      setInstalled(true);
    } catch (e) {
      setError(errorMessage(e));
    }
    setPercent(null);
  };
  const { url, terms } = LICENSES[engine];
  return (
    <>
      <p className="note">
        <button type="button" className="link" title={DATALAB} onClick={() => void api.openLink(DATALAB)}>Powered by Datalab</button>
      </p>
      <p className="note">
        {terms}{" "}
        <button type="button" className="link" title={url} onClick={() => void api.openLink(url)}>Read the licence</button>
      </p>
      {installed === true && <p className="note" role="status">Models are on this computer.</p>}
      {installed === false && percent === null && (
        <>
          <p className="note">The models are not included. Download them once from Hugging Face; your documents are never sent.</p>
          <button type="button" className="outline" onClick={() => void download()}>{engine === "Indra" ? "Accept licence and download" : "Download models"} ({megabytes} MB)</button>
        </>
      )}
      {percent !== null && <progress aria-label="Downloading models" max={100} value={percent} />}
      {error && <p className="note" role="alert">{error}</p>}
    </>
  );
}
