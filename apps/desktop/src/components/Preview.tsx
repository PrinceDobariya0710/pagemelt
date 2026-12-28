import { useState, type ReactNode } from "react";
import Markdown, { type Components } from "react-markdown";
import rehypeRaw from "rehype-raw";
import rehypeSanitize, { defaultSchema } from "rehype-sanitize";
import remarkGfm from "remark-gfm";
import { api, errorMessage } from "../lib/api";
import { webUrl } from "../lib/links";

/** GitHub's sanitize schema (no scripts, styles or event handlers), plus cell spans. */
const schema = {
  ...defaultSchema,
  attributes: {
    ...defaultSchema.attributes,
    td: [...(defaultSchema.attributes?.td ?? []), "colSpan", "rowSpan"],
    th: [...(defaultSchema.attributes?.th ?? []), "colSpan", "rowSpan"],
  },
};

/**
 * Rendered Markdown of an untrusted document. Raw HTML (our tables, `<sup>`) is parsed
 * and then sanitized. There are no anchors, so nothing can navigate the window, and no
 * images, so nothing is fetched.
 */
export default function Preview({ markdown }: { markdown: string }) {
  const [asked, setAsked] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const components: Components = {
    a: ({ href, children }) => <Link href={href} onAsk={setAsked}>{children}</Link>,
    // Wide tables scroll sideways instead of squeezing numbers into fragments.
    table: ({ children }) => <div className="table-scroll" tabIndex={0} role="region" aria-label="Table, scrolls sideways"><table>{children}</table></div>,
    img: ({ alt }) => <span>[Image{alt ? `: ${alt}` : ""}]</span>,
  };
  const open = async (url: string) => {
    setAsked(null);
    try {
      await api.openLink(url);
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  return (
    <div className="preview">
      {asked && (
        <div className="confirm" role="alertdialog" aria-label="Open this link in your browser?">
          <strong>Open this link in your browser?</strong>
          <code>{asked}</code>
          <div>
            <button type="button" className="outline" autoFocus onClick={() => setAsked(null)}>Cancel</button>
            <button type="button" className="solid" onClick={() => void open(asked)}>Open</button>
          </div>
        </div>
      )}
      {error && <p role="alert">{error}</p>}
      <Markdown remarkPlugins={[remarkGfm]} rehypePlugins={[rehypeRaw, [rehypeSanitize, schema]]} components={components}>{markdown}</Markdown>
    </div>
  );
}

function Link({ href, children, onAsk }: { href: string | undefined; children?: ReactNode; onAsk: (url: string) => void }) {
  const url = webUrl(href);
  if (!url) return <span>{children}</span>;
  return <button type="button" className="link" title={url} onClick={() => onAsk(url)}>{children}</button>;
}
