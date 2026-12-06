<p align="center"><img src="assets/scour.png" width="96" alt=""></p>

# Scour

A free, open-source PC cleaner and optimizer for Windows 11. No ads, no upsells, no data collection.

**Download:** the latest `Scour-x.y.z-setup.exe` from [Releases](../../releases). Also in winget once listed: `winget install Scour`.

## What it does

| Area | Features |
|---|---|
| Cleaning | Health Check, Custom Clean (Windows, browsers, apps, games), file preview before deleting, exclusions, clean history |
| Automatic | Smart Cleaning (when junk passes a size you choose), scheduled cleaning (daily, weekly or at sign-in), clean when a browser closes |
| Speed | Performance Optimizer (put startup programs and background tasks to sleep), Startup manager |
| Apps | Uninstaller with leftover cleanup, Software Updater (winget), browser extension permission check |
| Space | Disk Analyzer (by type, folder map, largest files), Duplicate Finder |
| System | System Restore points, Drive Wiper (free space only) |
| Privacy | Cookie Manager (keep chosen sites signed in), browser history/sessions/form data, Firefox history without losing bookmarks, database compacting, recent-file lists and Run history, clipboard, file shredder (also in Explorer's right-click menu), decoy files |
| Expert mode | Locked by default: saved passwords, folder view history (shellbags), Deep Scan (Thumbs.db, .DS_Store, .bak, Office ~$ files anywhere), Drive Wiper, decoy files |
| Rules | 70+ built-in cleaners as simple data files, your own rules folder, and optional community rules (Winapp2.ini, thousands of apps) downloaded only when you press the button |
| Command line | `Scour.exe --list`, `--preview`, `--clean <ids or --defaults>`, `--shred <path>` for scripts and Task Scheduler |
| Portable | Put an empty `portable.txt` next to `Scour.exe` to keep all settings beside it (USB sticks) |
| Advanced | Conservative registry fixer with backup and undo, optional driver updates from Windows Update |

## How it compares

| | Scour | CCleaner Free | BleachBit |
|---|---|---|---|
| Price | Free, no paid tier | Free; many features need Pro | Free |
| Open source | Yes (MIT) | No | Yes (GPL) |
| Ads or upgrade prompts | None | Yes | None |
| Startup manager, uninstaller | Yes | Yes | No |
| Disk analyzer, duplicate finder | Yes | Yes | No |
| Scheduled and automatic cleaning | Yes | Pro only | No |
| Cleans hundreds of apps | Yes, with the optional community rules | Yes | Yes |
| Keep chosen sites' cookies | Yes | Pro only | Yes |
| File shredder, free-space wiper | Yes | Wiper only | Yes |

Checked December 2026. Tell us if something changed.

## Privacy

Scour's only connection of its own is a once-a-day check for a new version on GitHub, which you can turn off. Details in [PRIVACY.md](PRIVACY.md).

## Help make it better

- **Report a problem:** use the button in the top right of Scour. It shows you everything before anything is shared.
- **Add an app to clean:** no programming needed. See [CONTRIBUTING.md](CONTRIBUTING.md).
- **Security issues:** see [SECURITY.md](SECURITY.md).

## Build from source

Install Rust (https://rustup.rs) and the Microsoft C++ Build Tools, then run `cargo build --release`, or double-click `build.bat`.
