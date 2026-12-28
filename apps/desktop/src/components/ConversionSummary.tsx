import { conversionSummary, documentMarkdown, engineLabel, estimateTokens, formatElapsed, shortCount, tokenSavings } from "../lib/logic";
import type { Doc, DocumentSummary } from "../types";

interface Props {
  doc: Doc;
  summary: DocumentSummary;
  onReview: () => void;
  onClose: () => void;
}

/** What the conversion did, in one strip under the top bar. */
export function ConversionSummary({ doc, summary, onReview, onClose }: Props) {
  const s = conversionSummary(doc);
  // The view already carries the user's fixes.
  const tokens = tokenSavings(estimateTokens(documentMarkdown(doc, {})), doc.pages.length);
  const facts: [string, string][] = [
    ["Pages processed", `${s.processed} of ${summary.pages}`],
    ["Text layer / OCR", `${s.textLayer} / ${s.ocr}`],
    ["Engine", [engineLabel(summary.engine), ...s.models].join(" · ")],
    ["Conversion time", formatElapsed(summary.elapsed_ms)],
    ["Pages failed", String(summary.failed_pages)],
    ["Checks to review", String(s.toCheck)],
    ["Tokens for an AI model", `${shortCount(tokens.markdown)} as Markdown vs ≈${shortCount(tokens.pdf)} as PDF: ${tokens.percent}% fewer (estimate)`],
  ];
  return (
    <section className="summary" aria-label="Conversion summary">
      <dl>
        {facts.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      {s.toCheck > 0 && <button type="button" className="solid" onClick={onReview}>Start reviewing</button>}
      <button type="button" className="outline" onClick={onClose}>Close</button>
    </section>
  );
}
