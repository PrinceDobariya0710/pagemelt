# Pagemelt UI spec

Dec 27, 2026

## Screens and sizes

Pagemelt converts PDFs to Markdown on the user’s own computer and shows what needs checking. This spec records [the wireframes](https://claude.ai/artifact/9ZCsw3FAaiPszUAAobks69): one screen component shown on seven boards.

| Board | Size | Theme | Shows |
| --- | --- | --- | --- |
| macOS desktop | 1280×800 | Follows system | Review screen |
| Windows desktop | 1280×800 | Dark | Review screen |
| First run | 1280×800 | Follows system | Drop area |
| Ubuntu laptop | 1024×700 | Light | Review screen, compact |
| Phone (later), files | 390×844 | Follows system | File list |
| Phone (later), page | 390×844 | Follows system | Original page |
| Phone (later), Markdown | 390×844 | Dark | Result and number check |

## Layout and behaviour

The review screen has a 56px top bar, three columns (files, original page, result) and a 32px status bar.

| Area | Contents | Behaviour |
| --- | --- | --- |
| Top bar | Window controls for each system, file name, Next to check, Copy, Export, Settings | Next to check selects the flagged table. After confirming, it steps through the blocks. |
| Files (248px) | Add button, files with status and one bar per page | Statuses: Check 1 number, Converting page 4 of 12, Ready, Waiting |
| Below the files | “1 number to check” and Show me | After confirming: “Nothing left to check” and Browse blocks |
| Original page | The page and a Show layout toggle | Show layout outlines each block and tags it Heading, Text or Table. Hovering or clicking a block selects its Markdown. |
| Result | Markdown, Preview and JSON views | Markdown is editable, with line numbers. Focusing a block highlights it on the page. |
| Status bar | Page 1 of 3, About 90 tokens, On this computer | Hidden on phones |
| Settings | Theme (System, Light, Dark), Save to, Language | Opens as a panel under the top bar |

### Checking a number

1. The flagged cell is outlined on the page, and the file reads “Check 1 number”.
2. A card in the Markdown view shows the page crop (13,500) beside the value read (3,500).
3. The user corrects the value and selects Confirm.
4. The table updates, the card closes and the file becomes Ready.

### First run

The empty screen shows a melting-page icon, “Drop a PDF to begin”, a note that nothing is uploaded, and Choose files.

### Smaller windows

- At 1100px or less, the file column narrows to 208px and Copy is hidden.
- Above 720px the lines between panes can be dragged (or moved with the arrow keys; double-click resets), and the original page (Ctrl or Cmd+Shift+1) and the result (Ctrl or Cmd+Shift+2) can each be hidden, never both. Widths and hidden panes are remembered.
- At 720px or less, one pane shows at a time, with Files, Page and Markdown tabs at the bottom. Buttons grow to 44px.

## Visual style

The interface is monochrome, with orange kept for selection, focus and items to check.

| Colour role | Light | Dark |
| --- | --- | --- |
| Surface | #ffffff | #111214 |
| Page background | #f3f4f5 | #0a0b0c |
| Text | #0d0f12 | #eef0f2 |
| Secondary text | #5d636d | #a0a6af |
| Lines | #e6e8eb | #23262a |
| Accent | #c2410c | #ff8a50 |
| Accent background | #fff1ea | #2a170e |

- Fonts: Geist for the interface at 13px, Geist Mono for Markdown, file name and status bar.
- The original page stays white with a serif font in both themes.
- Corners are 8px on controls and 12px on the check card and settings panel.
- A green dot marks “On this computer”.

## Gaps and open questions

The wireframes show the main path with sample data, so these still need design or a decision.

- [ ] Design error, drag-over and more-than-one-number states.
- [ ] Define what Add, Choose files, Copy and Export do.
- [ ] Design moving between pages; only page 1 is shown.
- [ ] Make Preview and JSON follow Markdown edits. Preview reflects only the confirmed number.
- [ ] Decide whether the check card also appears in Preview and JSON.
- [ ] Decide whether the JSON view (blocks with positions) is in version 0.1.
- [ ] Bundle the fonts or use system fonts. The design loads Geist from Google Fonts, but the app works offline.
- [ ] Add icons to file statuses, so colour and words are not the only cues.
- [ ] Refine or replace the melting-page icon.
