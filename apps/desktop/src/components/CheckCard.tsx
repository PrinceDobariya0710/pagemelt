import { cropRatio, cropStyle } from "../lib/logic";
import type { BBox, CheckReason } from "../types";

const TITLES: Record<CheckReason, string> = {
  low_confidence: "Check this text",
  scanned_table: "Check this table",
  uneven_table_rows: "Check this table",
  empty_label_column: "Check this table",
  poor_text_layer: "Little or no readable text",
  currency_glyph: "The PDF may store ₹ as another character; confirm or fix",
  garbled_text: "Text may be garbled; compare with the page, or Convert again with OCR",
};

interface Props {
  reason: CheckReason;
  bbox: BBox | null;
  imageUrl: string | null;
  /** Page width over height, so the crop is not stretched. */
  pageRatio: number;
  value: string;
  /** "Check 3 of 6" among the document's open checks. */
  position: string | null;
  onChange: (value: string) => void;
  onConfirm: () => void;
  onShow: () => void;
}

/** The page crop beside what was read. Confirm after correcting it. */
export function CheckCard({ reason, bbox, imageUrl, pageRatio, value, position, onChange, onConfirm, onShow }: Props) {
  return (
    // A click anywhere that is not a control leads to the source; the button does it by keyboard.
    <div className="card" role="group" aria-label={TITLES[reason]} onClick={(e) => !(e.target as Element).closest("textarea,button,label") && onShow()}>
      <div className="card-head">
        <strong>{TITLES[reason]}</strong>
        <span>{position ?? "Compare it with the page"}</span>
        <button type="button" className="outline" onClick={onShow}>Show on page</button>
      </div>
      <div className="card-grid">
        <div>
          <div>On the page</div>
          <div className="crop" role="img" aria-label="Enlarged crop of the page for this check" style={bbox && imageUrl ? { ...cropStyle(bbox, imageUrl), aspectRatio: cropRatio(bbox, pageRatio) } : undefined} />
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
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && !e.repeat) onConfirm();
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
