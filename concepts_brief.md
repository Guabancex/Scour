# Scour 3.6 "Trust First": functionality, speed and reliability

* **Author:** Brian Saint-Hilaire
* **Date:** 2026-12-16

## Overview

Scour is a free, open-source Windows 11 cleaner (Rust and egui, about 9,600 lines, 18 pages).
It was built fast, feature by feature, and has never had a dedicated pass on speed or
reliability. The question was how to improve its functionality, speed and reliability.

Seven independent reviewers read the code, each from a different angle:
- architecture and design
- code accuracy
- scope and simplicity
- how ordinary users understand it
- testing and readiness
- code structure
- trade-offs and inventive fixes

They agree on one thing: **the next release should fix broken promises, not add features**.
Several of Scour's own rules are broken in today's code. Speed work comes second, and only
after it can be measured.

The answers to the clarifying questions are in `brainstorm_hypothesis.md`.

## Analysis

### 1. Scour's safety promises are broken in the code today

**The clean doesn't delete what the preview showed.** All seven reviewers raised this on
their own. Analyze and Run Cleaner both call `clean::run`, so cleaning walks the folders a
second time and deletes whatever matches at that moment (`clean.rs` 512 to 591,
`main.rs` 321 to 329). Specifically:
- **New files.** Files created after the preview are deleted without ever being shown.
- **The 5,000-file cap.** The preview lists at most 5,000 files per item (`SAMPLES`), but the
  clean deletes every match.
- **No preview at all.** "Run Cleaner" works without Analyze, and the Dashboard
  "Free Space" button skips the scan entirely (`main.rs` 553).
- **Automatic cleans.** Scheduled cleans, sign-in cleans and Smart "Clean automatically" all
  delete with no preview (`auto.rs` 142, 238 to 243).
- **Recycle Bin.** It is ticked by default, and the preview shows only its total.
- **Exclusions are too broad.** They match any part of a path, so an exclusion like "log"
  also skips unrelated files (`clean.rs` 471).

**Restore points can fail silently.** The administrator tasks throw away the result of
creating a restore point (`elevated.rs` 57 and 63). Windows often refuses to make one:
- System Protection is turned off.
- A restore point was already made in the last 24 hours.

The Windows Privacy page and the driver dialog still promise "a restore point is made first".

**Undo isn't really undo.** Windows Privacy "Undo" writes back Windows' built-in defaults, not
the value the user had before (`telemetry.rs` 404 to 409). On a work PC, or after another
privacy tool, Undo wipes those existing settings.

**Half-finished privacy changes.** Per-user privacy settings are written before Windows asks
for administrator permission. If the user says No, half the change stays, but the message
only says permission was refused.

### 2. Real bugs found

- **Clearing cookies when a browser closes never works.** The background helper keeps the
  browser's lock files open, and the cookie step then decides the browser is still running.
  Every profile is skipped, with no message (`auto.rs` 221 to 231, `db.rs` 93, 140, 181).
- **The Firefox preview writes to disk.** Analyze opens Firefox's databases in write mode
  without checking they exist, so it can create empty database files. Analyze is meant to
  only read (`db.rs` 9, 200 to 213).
- **The browser can start mid-clean.** `db::run` checks that the browser is closed, lets go
  of the lock, and only then edits the database. The browser can start in between.
- **Software Updater shows nothing on non-English Windows.** It looks for the English column
  names "Id", "Version" and "Available" (`updates.rs` 25, 34). winget translates those, so on
  German or French Windows the list is empty. Chinese and Japanese app names take two columns
  each, which shifts the table and loses those rows.
- **A possible crash on some non-English text.** `winapp2::expand` lowercases a string and
  then cuts the original string at positions found in the lowercased copy. Some characters
  change length when lowercased, so the positions can land in the wrong place. `sys::redact`
  already guards against this.
- **Registry lookups go to the wrong place.** Any registry path that isn't HKLM is treated as
  the current user, so HKCR and HKU lookups go astray (`registry.rs` 169 to 174).
- **Settings changes can be lost.** If the settings lock isn't obtained within 2 seconds, the
  save goes ahead anyway and can overwrite a change made by the background helper.

### 3. Speed: the slow spots are not where the plan assumed

The original plan was to make scans parallel. Reviewers pointed to cheaper, larger wins:

- **Freezes:**
  - Loading the cleaners, which includes checking Winapp2's thousands of rules against the
    disk and registry, runs on the window's own thread at start-up and on every reload
    (`main.rs` 186, 986).
  - The settings lock can block the window for up to 2 seconds.
  - The Windows Privacy page reads the registry while drawing.
  - Duplicate Finder's keep newest/oldest buttons read every file's date on the window's
    own thread.
- **A second lookup for every file.** Each walker asks Windows for a file's details again
  (`symlink_metadata`), although the folder listing already supplied them on Windows.
- **Walking the disk twice** (the preview and then the clean). Fixing section 1 removes this.
- **Background helper:** it rescans every default item every 30 minutes, and reloads every
  cleaner file each time a browser closes.
- **No cancel.** Cleaning can't be stopped: the clean loop never checks the existing Stop
  switch. There are also four separate folder walkers. The Disk Analyzer's walker already
  supports Stop and progress.
- **No way to measure it.** No benchmarks exist, so "under 10 seconds" and "no freeze over
  100 ms" can't be checked yet.

Running scans in parallel can be **slower** on spinning hard drives. Measure before using it.

### 4. Testing gaps

- **The link-safety test doesn't run on Windows.** The test that stops Scour following a link
  out of a folder is marked Unix-only, so CI (which runs only on Windows) skips it. Windows
  folder junctions and OneDrive online-only files are never tested. Deleting an online-only
  file can also delete the user's cloud copy.
- **Releases are checked less than everyday builds.** They use whatever Rust is newest, skip
  the lint and format checks, and nobody installs or launches the finished installer.
- **CI isn't Windows 11.** The build machine runs Windows Server, so restore points, Store
  apps, Windows Home and non-English Windows are never tested.
- **Some code has no tests.** The elevated tasks have none, and much of the Windows-only
  safety code only has stand-ins on Linux.
- **Crash reports lose function names.** `strip = true` removes them from release builds, so
  backtraces are hard to read. The pre-filled GitHub issue cuts the report at 5,000
  characters, and the web address can then exceed GitHub's limit.

### 5. Confusing or frightening for an ordinary user

- **Windows Privacy:**
  - Every switch starts ticked, and one click changes 20 settings with no confirmation.
    Some of those make Edge and Chrome say "managed by your organization", which can look
    like malware.
  - The same tick boxes drive both "Protect" and "Undo".
  - The amber "Sharing" label sounds like a data leak is happening now.
- **The delete confirmation:** it shows no file count or size, and doesn't say that the files
  skip the Recycle Bin.
- **Deep Scan:** every result is pre-ticked, including `.bak` files, which may be someone's
  only backup.
- **Typed paths:** Shred, Deep Scan and decoy files make the user type a folder path, with no
  Browse button.
- **Error messages:** they don't say what changed or what to try next.
- **Jargon:** terms like "chaff", "TRIM", "CEIP" and "WAP push" go unexplained.

### 6. Scope: trust through subtraction

- **Hide behind Expert mode:**
  - **Registry fixer.** Microsoft doesn't support registry cleaners, and removing dead entries
    gives no speed gain users can notice.
  - **Driver updates.** These are the same drivers Windows Update already offers under
    Optional updates, with more risk if an install goes wrong.
  - **Decoy files.** They clutter Documents and give no real privacy.
  - **Drive Wiper.** It only runs Windows' own tools.
- **Merge** Performance Optimizer into Startup, since both show the same list.
- **Skip new "premium features" in this release.** 18 pages is already more than has been
  tested.

### 7. Trade-offs that can be designed away

- **Preview versus clean.**
  - **Exact list:** the scan saves an exact list of files (path, size, modified date). The
    clean deletes only files on that list that haven't changed, and counts the rest as
    "changed since scan". "What you saw is what gets deleted" then holds by design. It also
    removes the second disk walk.
  - **Optional holding area:** on the same drive, moving a file there is an instant rename.
    The holding area is emptied after 24 to 72 hours, or straight away when disk space is
    low, so a short-term "Undo last clean" costs almost nothing.
- **No telemetry versus knowing about crashes.**
  - Ship debug symbols as a separate file on each GitHub release.
  - On a crash, write a local diagnostics zip with personal paths hidden.
  - The user can choose to attach that zip to a GitHub issue. Nothing leaves the PC on its
    own.
- **Undo versus simplicity.** Before every system change, record the previous value in a
  local journal. Undo replays the journal, and the restore point stays as a second safety
  net.
- **Thorough versus fast background scans.** Keep each item's totals from the last scan.
  Later, Windows' change journal (the USN journal) could be used to rescan only folders that
  changed.

### Ideal Final Result

The ideal end state is one engine with clear stages: scan, then an exact file list, then
apply only that list, with a journal for undo. Every page goes through it, so new features
get the same safety and speed for free. Re-scans cost close to nothing. Every failure leaves
a readable local report that only the user can choose to share.

## Goals vs. Non-Goals

* **In-Scope Goals (3.6 "Trust First"):**
  1. **Exact-list cleaning:**
     - The clean deletes only what Analyze listed, and only files whose size and date
       haven't changed.
     - Run Cleaner and Free Space require a scan first.
     - The confirmation shows the file count, the size, and whether files go to the
       Recycle Bin.
     - The 5,000-file display cap stays, but the clean list is complete.
  2. **Automatic cleans** use only the categories the user approved. Each one is logged on a
     visible "Recent cleans" list. The Recycle Bin is not ticked by default.
  3. **Journal for system changes:** Windows Privacy, Startup and registry changes record the
     previous values, and Undo restores them.
  4. **Restore point failures:** if no new restore point was made, the user is told and asked
     before Scour continues.
  5. **Windows Privacy page:**
     - Nothing starts ticked except a safe recommended set. Browser policies and speech are
       never pre-ticked.
     - One switch per setting that shows its real state, plus a confirmation that lists the
       changes.
     - The administrator prompt comes first, so changes are never left half-done.
     - "Sharing" is renamed to "Windows default".
  6. **Bug fixes:**
     - cookie cleaning when a browser closes
     - Firefox preview creating empty files
     - the browser starting mid-clean
     - Software Updater on non-English Windows (use structured winget output; leave
       "Unknown" versions unticked)
     - the lowercasing crash
     - HKCR and HKU registry paths
     - the settings lock
  7. **Speed:**
     - Move cleaner loading and registry reads off the window's thread.
     - Use one folder walker, based on the Disk Analyzer's, with Stop and progress, and with
       no second lookup per file.
     - Read settings once per run.
     - Make the background helper reuse its last results.
  8. **Measurement:**
     - per-item timing in the local clean log
     - a CI benchmark on a generated folder tree
     - a warning in debug builds when a frame takes over 100 ms
  9. **Testing:**
     - Run the link-safety test on Windows, using real junctions and symlinks.
     - Give releases the same pinned Rust and the same checks as CI.
     - Add a release smoke test: install silently, run `--list`, uninstall.
     - Add a CI end-to-end test on a fake profile folder, using a new `--preview --json`
       output.
     - Add tests for the elevated tasks.
     - Add a settings `version` field.
  10. **Clearer wording:**
      - Error messages that say what happened, what changed, and one thing to try.
      - Deep Scan results unticked by default.
      - Browse buttons for folder paths.
      - Plain-English explanations for jargon.
  11. **Scope cuts:**
      - Registry fixer, driver updates, decoy files and Drive Wiper behind Expert mode.
      - Performance Optimizer merged into Startup.
      - `telemetry.rs` renamed `win_privacy.rs`.
  12. **Crash reports:**
      - Upload debug symbols to each release.
      - Replace the pre-filled GitHub issue (which is cut short) with "Save diagnostics zip".
* **Out-of-Scope Non-Goals:**
  - new features or pages
  - any telemetry or automatic upload
  - Undo for deleted cache files (beyond the optional holding area)
  - running scans in parallel before benchmarks show it helps
  - USN change-journal scanning (left for a later release)
  - splitting main.rs into page modules in this release (see Key Decisions)
  - macOS and Linux

## Alternatives Weighed

- **"Speed first": run scans in parallel straight away.** Rejected by the reviewers. The real
  stalls come from work on the window's thread, the disk being walked twice, and a second
  lookup per file. Parallel reads can be slower on spinning hard drives, and with no
  benchmarks the gain can't be shown.
- **A full Undo for file cleaning via the Recycle Bin.** Rejected by the reviewers: sending
  gigabytes of cache to the Recycle Bin is slow and fills it. Instead, the exact file list
  guarantees the deletion matches the preview, with an optional short-lived holding area on
  the same drive.
- **Remove the registry fixer and driver updater completely.** Rejected. Feature lists drive
  reviews and stars, and both are already careful. They move behind Expert mode instead.
- **Remove "Clean automatically".** Rejected. Hands-off cleaning is what many users want. It
  stays, but limited to categories the user approved, and with a visible log.
- **Build a new diagnostics bundle from scratch.** Rejected. A basic version already exists
  (the crash handler, "Open logs folder" and "Report a problem"). This release only fixes its
  gaps: function names in crash reports, reports being cut short, and hiding personal paths.
- **Split main.rs into page modules first, as a precondition** (structure review). Postponed.
  It is a large move with no visible benefit to users. The safety fixes are localized enough
  to make without it. It becomes the first task of 3.7, before any new features.
- **Add new "premium features" in the same release** (part 4 of the original hypothesis).
  Rejected by all seven reviewers. It works against the reliability goal.

## Key Decisions & Staging for Next Steps

The team settled these itself, as the author asked.

1. **Release theme:** 3.6 is "Trust First". Order of work: safety promises (goals 1 to 5),
   then bugs (6), then speed (7), measurement (8), tests (9), wording (10), scope (11) and
   crash reports (12).
2. **The deletion rule is restated:** "Scour deletes only files that were listed in a preview
   you saw, or that belong to a category you approved for automatic cleaning."
3. **The exact file list is the core change.** The cleaning engine moves to two stages: scan
   produces a list of files, and apply takes only that list. Every page that deletes will use
   it over time. In 3.6, it applies to Custom Clean, the Dashboard and automatic cleans.
4. **Journals cover system changes only** (registry, privacy, startup), not files. Users who
   changed privacy settings with 3.5 or earlier have no journal. For them, Undo goes back to
   Windows' defaults, and the app says so.
5. **Speed work starts with measurement.** Parallel scanning comes only if the benchmark shows
   a gain on both SSDs and hard drives.
6. **The main.rs split is 3.7's first task,** and comes before any new feature.
7. **Before every release, test by hand** with a short checklist on Windows 11 Home in Windows
   Sandbox or a virtual machine. Include one non-English install and one standard (non-admin)
   account.

## Reviewer sources

- architecture and design
- codebase accuracy
- scope and simplicity
- user comprehension
- implementation readiness
- structure
- inventive catalyst

Each reviewer read the code in a fresh context and had no access to this conversation.
