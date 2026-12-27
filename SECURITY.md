# Security policy

Pagemelt opens PDFs from anywhere, so a file that crashes, hangs or takes over the converter is a security bug.

## Reporting a vulnerability

Please report privately through [GitHub security advisories](https://github.com/PrinceDobariya0710/pagemelt/security/advisories/new). Do not open a public issue.

Include, if you can:

- what happens and what you expected;
- the Pagemelt version and operating system;
- a file that triggers it. If the file is private, describe it instead.

You will get a reply within 7 days. We will agree on a disclosure date once a fix is ready.

## Supported versions

Only the latest release gets security fixes. There is no release yet.

## Design notes

- PDF parsing and OCR run in a separate worker process with memory and time limits, so a hostile file can fail without closing the app.
- Pagemelt makes no network calls except downloads and links the user approves.
- Model files are checked by hash before they load.
