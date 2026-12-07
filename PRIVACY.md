# Privacy

Scour collects no data about you or your PC. There is no telemetry, no analytics, no account and no ads.

## The one connection Scour makes

Once a day at most, Scour asks GitHub whether a newer version exists (`api.github.com`, the latest release of this repository). Like visiting any website, GitHub sees your IP address. Nothing else is sent. Turn it off in **Settings > Updates and privacy**.

Three things go online only when you press their buttons:

- **Community cleaning rules** (Settings) downloads the public Winapp2.ini list from GitHub (`raw.githubusercontent.com`).

- **Software Updater** runs `winget`, Microsoft's package manager.
- **Drivers** asks Windows Update.

## What stays on your PC

Settings, logs, crash files and a history of cleans are kept in `%LOCALAPPDATA%\Scour`. Registry backups go to `Documents\Scour Backups`. Nothing in these folders is ever sent anywhere.

## Reporting a problem

**Report a problem** shows you the full text of a report first. Your Windows user name is replaced with `%USERPROFILE%`. The text only leaves your PC if you submit it yourself on GitHub, or copy and paste it somewhere.
