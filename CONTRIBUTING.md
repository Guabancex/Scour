# Contributing

Thanks for helping. The most useful contributions are new things to clean, bug reports with Scour's diagnostics, and translations (once they open).

## Add an app to clean (no Rust needed)

1. Open the `cleaners` folder and pick the file that fits (`apps.toml`, `browsers.toml`, …), or create a new `.toml` file.
2. Copy an existing `[[item]]` and change it. The fields are explained in `cleaners/README.md`.
3. Write a `note` that says plainly what the files are and what someone loses by deleting them.
4. Only set `default = true` for things nobody misses (caches that rebuild themselves).
5. Open a pull request. The automatic tests check that every file is valid and every `id` is unique.

Never add anything that holds documents, saved games, passwords, bookmarks or settings people would miss.

## Build and test

```
cargo test        # includes the layout test at 100%, 125%, 150% and 175% scaling
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Every push is built on Windows by GitHub Actions. Download the `.exe` from the run's **Artifacts** section.

## Won't add

These keep Scour small and trustworthy. Ideas on this list will be closed.

- Telemetry, analytics, accounts, ads, or offers for other software.
- "Boost" or "RAM optimizer" features that close programs or empty memory. Windows manages memory better.
- Aggressive registry cleaning (file types, COM, services, uninstall entries).
- Installing updates or drivers without asking.
- Wiping a whole drive.
- Scare messages ("1,248 problems found!").
- Paid features or a "Pro" version.
