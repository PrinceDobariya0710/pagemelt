# Microsoft Store listing

Text to paste into Partner Center. The Store does not want links or HTML in the description.

## Properties

| Field | Value |
| --- | --- |
| Category | Productivity |
| Does the app access, collect or transmit personal information? | Read the question's exact wording first. Pagemelt sends no personal information to us; it opens files the user picks and stores the results on their computer |
| Privacy policy URL | `https://github.com/PrinceDobariya0710/pagemelt/blob/main/docs/PRIVACY.md` (opens for others once the repository is public) |
| Website | `https://github.com/PrinceDobariya0710/pagemelt` |
| Support contact | `https://github.com/PrinceDobariya0710/pagemelt/issues` |
| Price | Free |
| Audience | **Private audience**, set before the first submission |
| System requirements | 64-bit Intel or AMD PC, keyboard, mouse |

## Short description

> Turn PDFs into Markdown you can check, on your own computer.

## Description

> Pagemelt turns PDFs into clean Markdown for notes, documents and AI tools. It runs on your own computer, so your documents are never uploaded.
>
> Most converters give you text and hope it is right. Pagemelt shows the original page beside the result and points to the places worth checking, such as a doubtful word or a table that may have come apart.
>
> HOW IT WORKS
> 1. Drop in a PDF. Conversion starts at once.
> 2. Review the page and its Markdown side by side.
> 3. Jump through the places to check, and fix them where they are.
> 4. Copy the Markdown or save it as a file.
>
> PRIVATE BY DESIGN
> No account, no ads and no tracking. Conversion works without internet. Pagemelt goes online only when you choose to download an optional model or open a link.
>
> GOOD TO KNOW
> This is a beta. Please check important text and numbers against the original page. Tables, especially scanned ones, can have rows or cells in the wrong place. Scanned pages take longer than normal PDFs. Scans in Hindi, Gujarati and other Indian scripts need an optional download, Indra OCR by Datalab, which has its own licence with limits for larger companies. Password-protected PDFs are not supported.
>
> Pagemelt is free.

## Features

- Converts normal and scanned PDFs to Markdown
- Shows the original page beside the result
- Points to text and tables worth checking
- Lets you edit, preview, copy and export
- Works offline, with no account
- Keeps documents in folders

## What's new

> First beta for invited testers. Thank you for trying it. Please tell us about any PDF that converts badly, but do not send private documents.

## Search terms

pdf to markdown, pdf converter, markdown, ocr, scanned pdf, offline pdf, pdf to text

## Screenshots

Use the Windows app and a PDF you may show publicly. Take at least one; four is better.

1. A page beside its Markdown
2. A place to check, with its message showing
3. A table in the preview
4. The library with a few documents

Caption ideas: "See the page and the result together", "Know where to look", "Fix it on the spot", "Everything stays on your computer".

## Age rating answers

Choose the utility or productivity type. Answer from what the app does today:

| Topic | Answer |
| --- | --- |
| Violence, sexual content, language, drugs, gambling | None |
| Users talk to each other or share content through the app | No |
| Shares the user's location | No |
| Shares personal information with others | No |
| Purchases inside the app | No |
| Built-in web browser | No; links open in the user's own browser |

## Why the app needs `runFullTrust`

> Pagemelt is a desktop (Win32) app packaged as MSIX. It needs runFullTrust to open the PDF files the user picks, save Markdown where the user chooses, and run PDF parsing in a separate local process so that a damaged file cannot crash the app. It does not run as administrator, install services or drivers, or change system settings.

## Notes for the reviewer

> No account or sign-in is needed. To test: open the app, drop any PDF on the window, wait for it to finish, then review and export the Markdown. Conversion works offline. Optional: Settings > Advanced can download an extra reading model from Hugging Face; the app works fully without it.
