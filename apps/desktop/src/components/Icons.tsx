import type { StatusIcon } from "../lib/logic";

const base = { width: 14, height: 14, viewBox: "0 0 14 14", fill: "none", stroke: "currentColor", strokeWidth: 1.5, "aria-hidden": true } as const;

/** Status icons; each state also has a word, so colour is never the only cue. */
export function Status({ icon }: { icon: StatusIcon }) {
  switch (icon) {
    case "waiting":
      return <svg {...base}><circle cx="7" cy="7" r="5.25" /><path d="M7 4v3.2l2 1.3" /></svg>;
    case "converting":
      return <svg {...base} className="spin"><path d="M7 1.75a5.25 5.25 0 1 0 5.25 5.25" /></svg>;
    case "check":
      return <svg {...base}><path d="M7 1.75 12.6 11.5H1.4z" strokeLinejoin="round" /><path d="M7 5.5v2.8M7 10v.1" /></svg>;
    case "ready":
      return <svg {...base}><circle cx="7" cy="7" r="5.25" /><path d="m4.6 7.2 1.6 1.6 3.2-3.4" /></svg>;
    case "failed":
      return <svg {...base}><circle cx="7" cy="7" r="5.25" /><path d="m5 5 4 4M9 5l-4 4" /></svg>;
  }
}

export const Logo = () => (
  <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true"><path d="M3 2h12v8c0 2-2 1-2 3.5S11 17 10 16s0-3-2-3-1 4-3 3-2-3-2-6z" fill="currentColor" /></svg>
);

export const SettingsIcon = () => (
  <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><path d="M2 5h7M13 5h1M2 11h1M7 11h7" /><circle cx="11" cy="5" r="2" /><circle cx="5" cy="11" r="2" /></svg>
);

export const ChevronIcon = () => (
  <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><path d="M8.5 3 4.5 7l4 4" /></svg>
);

export const PlusIcon = () => (
  <svg width="14" height="14" viewBox="0 0 14 14" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><path d="M7 2v10M2 7h10" /></svg>
);

export const FolderIcon = () => (
  <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><path d="M1.5 3.5h4l1.2 1.5h5.8v6.5h-11z" /></svg>
);

export const FileIcon = () => (
  <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.3" aria-hidden="true"><path d="M3 1.5h5l3 3v8H3z M8 1.5v3h3" /></svg>
);

/** The melting page of the first-run screen. */
export const MeltingPage = () => (
  <svg width="96" height="112" viewBox="0 0 96 112" fill="none" aria-hidden="true">
    <path d="M8 4h60l20 20v52H8z" fill="var(--surface)" stroke="var(--line)" />
    <path d="M68 4v20h20" stroke="var(--line)" />
    <path d="M22 36h40M22 46h52M22 56h46" stroke="var(--faint)" strokeWidth="3" strokeLinecap="round" />
    <path d="M8 76h80v6c0 8-12 4-12 14s-10 12-10 2-10-10-10 0-4 16-12 12-2-16-12-16-4 14-14 10-10-14-10-22z" fill="var(--hot)" />
  </svg>
);
