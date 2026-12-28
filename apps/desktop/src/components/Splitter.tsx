import { useEffect, useRef } from "react";
import { dragWidth, keyWidth, type Range } from "../lib/panes";

interface Props {
  className: string;
  label: string;
  /** The id of the pane on the left, which this resizes. */
  controls: string;
  range: Range;
  /** Shows a width during a drag, without rendering React. */
  onDrag: (width: number) => void;
  /** Keeps a width; 0 restores the default. */
  onWidth: (width: number) => void;
}

/** The draggable line between two panes. */
export function Splitter({ className, label, controls, range, onDrag, onWidth }: Props) {
  const drag = useRef<{ x: number; from: number; to: number } | null>(null);
  const frame = useRef(0);
  useEffect(() => () => cancelAnimationFrame(frame.current), []);

  const end = () => {
    const d = drag.current;
    drag.current = null;
    cancelAnimationFrame(frame.current);
    frame.current = 0;
    // A click without movement keeps the default, and leaves double-click to reset.
    if (d && d.to !== d.from) onWidth(d.to);
  };

  return (
    <div
      className={`split ${className}`}
      role="separator"
      tabIndex={0}
      aria-label={label}
      aria-orientation="vertical"
      aria-controls={controls}
      aria-valuenow={range.value}
      aria-valuemin={range.min}
      aria-valuemax={range.max}
      title="Drag or use Left and Right to resize; double-click to reset"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        // No text selection while dragging.
        e.preventDefault();
        e.currentTarget.focus();
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { x: e.clientX, from: range.value, to: range.value };
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d) return;
        d.to = dragWidth(d.from, e.clientX - d.x, range);
        frame.current ||= requestAnimationFrame(() => {
          frame.current = 0;
          if (drag.current) onDrag(drag.current.to);
        });
      }}
      onLostPointerCapture={end}
      onDoubleClick={() => onWidth(0)}
      onKeyDown={(e) => {
        if (e.metaKey || e.ctrlKey || e.altKey) return;
        const width = keyWidth(e.key, e.shiftKey, range);
        if (width === null) return;
        // The window's arrow, Home and End keys turn pages.
        e.preventDefault();
        e.stopPropagation();
        onWidth(width);
      }}
    />
  );
}
