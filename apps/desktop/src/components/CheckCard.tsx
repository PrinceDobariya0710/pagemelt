import { cropRatio, cropStyle } from "../lib/logic";
import type { BBox } from "../types";

interface Props {
  bbox: BBox | null;
  imageUrl: string | null;
  /** Page width over height, so the crop is not stretched. */
  pageRatio: number;
  value: string;
  /** "1 of 3 on this page" when there are several. */
  position: string | null;
  onChange: (value: string) => void;
  onConfirm: () => void;
}

/** The page crop beside what was read. Confirm after correcting it. */
export function CheckCard({ bbox, imageUrl, pageRatio, value, position, onChange, onConfirm }: Props) {
  return (
    <div className="card" role="group" aria-label="Check this table">
      <div className="card-head">
        <strong>Check this table</strong>
        <span>{position ?? "Compare it with the page"}</span>
      </div>
      <div className="card-grid">
        <div>
          <div>On the page</div>
          <div className="crop" role="img" aria-label="Enlarged crop of the page for this table" style={bbox && imageUrl ? { ...cropStyle(bbox, imageUrl), aspectRatio: cropRatio(bbox, pageRatio) } : undefined} />
        </div>
        <div>
          <label htmlFor="read-value">We read</label>
          <textarea
            id="read-value"
            value={value}
            spellCheck={false}
            wrap="off"
            rows={value.split("\n").length + 1}
            onChange={(e) => onChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) onConfirm();
            }}
          />
        </div>
      </div>
      <div className="card-foot">
        <span>Ctrl or Cmd + Enter</span>
        <button type="button" className="solid" onClick={onConfirm}>Confirm</button>
      </div>
    </div>
  );
}
