# Anchored hypothesis: improving Scour's functionality, speed and reliability

Author: Brian Saint-Hilaire. Date: 2026-12-16.

## Self-answered clarification (the author asked the team to answer its own questions)

**What is Scour?** A free, open-source (MIT) Windows 11 PC cleaner written in Rust with egui
(about 9,600 lines in /home/claude/scour/src). Pages: Dashboard, Health Check, Custom Clean
(two-pane file list), Performance Optimizer, Software Updater (winget, includes unknown
versions and Store apps), Uninstaller, Startup, Browser Plugins, Disk Analyzer, Duplicate
Finder, System Restore, Drive Wiper, Privacy Tools, Windows Privacy (telemetry and
fingerprinting registry policies), Deep Scan, Registry fixer, Driver updates, Settings.
Cleaners are TOML files (cleaners/*.toml) plus user rules, Winapp2.ini and BleachBit
CleanerML (.xml). Admin work runs in a UAC-elevated copy of the exe with validated tasks.
Releases are built by GitHub Actions (CI + release with Inno Setup installer).

**What problem does this solve?** The app was written quickly across many feature requests
by someone who is not a programmer, with an AI doing the coding on Linux. It has never had
a structured pass on speed (scan times, UI stalls) or reliability (crashes, partial failures,
wrong deletions, behaviour on locked files, huge folders, slow disks, non-English Windows,
multiple users, Windows Home vs Pro). Nobody has run it on many real PCs.

**Who uses it, and what must always hold?** The general public on Windows 11, mostly
non-technical. Non-negotiable: never collect user data; the only automatic network use is
the update check (user-clicked downloads such as Winapp2 are allowed); never delete
something the user did not choose or could not see in the preview; every system change
must be undoable or covered by a restore point; free with no ads.

**How is it dealt with today?** Unit tests (23), a kittest layout test at 100 to 175 percent
scaling, clippy with warnings as errors, CI on Windows. No benchmarks, no crash telemetry
(by design), no field testing. Crash handler writes a local log only.

**Out of scope.** Accounts, cloud sync, paid tiers, any telemetry or analytics, macOS/Linux.

**How is success measured?** No reports of wrong or unexpected deletions; a full Smart Scan
on a typical PC in under 10 seconds; the window never freezes for more than 100 ms; GitHub
issues about crashes stay rare; reviews and GitHub stars grow.

## Hypothesis to stress-test

The highest-value next work for Scour is a focused "trust and speed" release rather than
more features: (1) make every scan and clean measurable and fast (parallel, cancellable,
streaming results), (2) make every destructive or system-changing action provably safe and
recoverable (dry-run equals real run, per-run undo where possible, journaled registry and
privacy changes), (3) make failures visible and fixable by a non-technical user without
telemetry (clear error messages, a local diagnostics bundle the user can choose to attach
to a GitHub issue), and (4) add the few functions users expect from a premium cleaner that
are missing, only where they reuse the existing engine.

Reviewers: read the code in /home/claude/scour (src/, cleaners/, .github/workflows/) to
ground every claim. Propose concrete improvements, rank them, and challenge the hypothesis.
