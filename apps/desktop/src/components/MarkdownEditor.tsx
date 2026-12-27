import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown } from "@codemirror/lang-markdown";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { openSearchPanel, search, searchKeymap } from "@codemirror/search";
import { Decoration, EditorView, keymap, lineNumbers } from "@codemirror/view";
import { Annotation, EditorState, StateEffect, StateField } from "@codemirror/state";
import { tags } from "@lezer/highlight";
import { useEffect, useImperativeHandle, useRef, type Ref } from "react";
import { applyEdit, blockAtOffset, joinBlocks, type BlockRange } from "../lib/logic";

export interface EditorHandle {
  openSearch: () => void;
}

interface Props {
  /** One Markdown string per block, in page order. */
  blocks: readonly string[];
  selected: number | null;
  /** Counts jumps to a check; each one puts the cursor on the selected block and scrolls to it. */
  reveal: number;
  onSelect: (index: number) => void;
  onEdit: (index: number, markdown: string) => void;
  handle?: Ref<EditorHandle>;
}

/** Marks a transaction that syncs text in from props, so it is not read back as a user edit. */
const external = Annotation.define<boolean>();
const select = StateEffect.define<BlockRange | null>();
const lineMark = Decoration.line({ class: "cm-selblock" });

/** The selected block's range, kept in step with edits. */
const selectedBlock = StateField.define<BlockRange | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(select)) return e.value;
    return value && tr.docChanged ? { from: tr.changes.mapPos(value.from, -1), to: tr.changes.mapPos(value.to, 1) } : value;
  },
});

/** Draws the selected block's lines. */
const selectionDecorations = EditorView.decorations.compute([selectedBlock], (state) => {
  const range = state.field(selectedBlock);
  if (!range) return Decoration.none;
  const marks = [];
  for (let n = state.doc.lineAt(range.from).number; n <= state.doc.lineAt(range.to).number; n++) {
    marks.push(lineMark.range(state.doc.line(n).from));
  }
  return Decoration.set(marks);
});

const headings = HighlightStyle.define([
  { tag: tags.heading, fontWeight: "600" },
  { tag: tags.strong, fontWeight: "600" },
]);

/**
 * CodeMirror over one page's Markdown. The text is the blocks joined by blank lines;
 * edits are mapped back to the blocks they touched. Everything it knows comes in as props.
 */
export function MarkdownEditor({ blocks, selected, reveal, onSelect, onEdit, handle }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const ranges = useRef<BlockRange[]>([]);
  const lastSelected = useRef<number | null>(null);
  // Callbacks change every render; the editor is created once and reads the latest.
  const latest = useRef({ onSelect, onEdit });
  latest.current = { onSelect, onEdit };

  useImperativeHandle(handle, () => ({ openSearch: () => view.current && openSearchPanel(view.current) }), []);

  useEffect(() => {
    const v = new EditorView({
      parent: host.current ?? undefined,
      state: EditorState.create({
        doc: "",
        extensions: [
          lineNumbers(),
          EditorView.lineWrapping,
          history(),
          markdown(),
          syntaxHighlighting(headings),
          search({ top: true }),
          keymap.of([...searchKeymap, ...historyKeymap, ...defaultKeymap]),
          selectedBlock,
          selectionDecorations,
          EditorView.contentAttributes.of({ "aria-label": "Markdown", spellcheck: "false" }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged && !u.transactions.some((t) => t.annotation(external))) {
              const r = applyEdit(u.startState.doc.toString(), ranges.current, u.state.doc.toString());
              ranges.current = r.ranges;
              for (const c of r.changed) latest.current.onEdit(c.index, c.markdown);
            }
            if (u.selectionSet || u.docChanged) {
              const index = blockAtOffset(ranges.current, u.state.selection.main.head);
              if (u.view.hasFocus && index !== lastSelected.current) {
                lastSelected.current = index;
                latest.current.onSelect(index);
              }
            }
          }),
        ],
      }),
    });
    view.current = v;
    return () => v.destroy();
  }, []);

  // Sync in text that did not come from typing: another page, a fix made in the check card.
  const joined = joinBlocks(blocks);
  useEffect(() => {
    const v = view.current;
    if (!v) return;
    ranges.current = joined.ranges;
    if (v.state.doc.toString() !== joined.text) {
      v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: joined.text }, annotations: external.of(true) });
    }
  });

  // Mark the block selected on the page, and bring it into view.
  const chosen = selected === null ? null : (joined.ranges[selected] ?? null);
  useEffect(() => {
    const v = view.current;
    if (!v) return;
    lastSelected.current = selected;
    v.dispatch({
      effects: [select.of(chosen), ...(chosen && !v.hasFocus ? [EditorView.scrollIntoView(chosen.from, { y: "nearest" })] : [])],
    });
    // `chosen` is a fresh object each render; its numbers are what matter.
  }, [selected, chosen?.from, chosen?.to, joined.text]);

  // After the effects above, so the text and the mark are already in place.
  useEffect(() => {
    const v = view.current;
    if (!v || !chosen || reveal === 0) return;
    // Back to the top first, so the check card stays in view when the line fits under it.
    const pane = host.current?.closest(".pane");
    if (pane) pane.scrollTop = 0;
    // A cursor, not a range: typing must not replace the whole block.
    v.dispatch({ selection: { anchor: chosen.from }, effects: EditorView.scrollIntoView(chosen.from, { y: "nearest", yMargin: 80 }) });
  }, [reveal]);

  return <div ref={host} className="cm-host" />;
}
