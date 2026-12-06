# Security

## Reporting a vulnerability

Please report security problems privately through GitHub: **Security > Report a vulnerability** on this repository. Don't open a public issue. You'll get a reply within 7 days.

## How Scour limits risk

- **Administrator tasks:** Scour restarts itself with a Windows permission (UAC) prompt and passes the task as plain arguments. It never writes a script to disk and runs it as administrator. The administrator side only accepts a fixed list of tasks and checks every value.
- **PowerShell:** only used, read-only or through Windows' own commands, where Windows has no simple native call: scheduled tasks, Store apps, Windows Update, and listing restore points. Commands are passed inline, never as script files, and never with `-ExecutionPolicy Bypass`.
- **Cleaning:** Scour never follows links or junctions out of a folder it cleans. It skips files in use and respects your exclusions.
- **Registry fixes:** each key is backed up first, every entry is checked again before it's removed, and changes can be undone.
- **Duplicates and leftovers:** these go to the Recycle Bin, never straight to permanent deletion.
- **Releases:** releases are built by GitHub Actions from the public source. Each one comes with SHA-256 checksums and build provenance. Signed builds follow once code signing is approved.
