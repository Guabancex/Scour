# Cleaners

Each `.toml` file here describes things Scour can clean. Every file in this folder is built into Scour automatically.
To add an app, copy an existing entry, change it, and open a pull request. See `CONTRIBUTING.md`.

Fields of an `[[item]]`:

| Field | Meaning |
|---|---|
| `id` | Unique short name, like `discord-cache` |
| `group` | Section in Custom Clean: Windows, Browsers, Privacy, Apps or Gaming |
| `name` | Label shown to people |
| `note` | What it is and what you lose by cleaning it (one or two sentences) |
| `default` | Ticked by default (only for things nobody misses) |
| `admin` | Needs administrator rights (then it's only ticked when Scour runs as administrator) |
| `min_age_hours` | Only delete files older than this |
| `dirs` | Folders whose *contents* are deleted (the folders stay) |
| `files` | Single files to delete |
| `profiles` | `{ root = "...", dirs = [...], files = [...] }`: for every profile folder inside `root` |
| `prefix` | `{ dir = "...", prefix = "...", ext = "..." }`: files in `dir` whose names start with `prefix` and/or end in `.ext` (at least one is required) |
| `browser`, `part` | Used by "clean when a browser closes": `part` is `cache`, `history` or `cookies` |
| `skip_if_update_pending` | Leave alone while Windows is installing an update |

Paths may use `%LOCALAPPDATA%`, `%APPDATA%`, `%TEMP%`, `%WINDIR%`, `%PROGRAMDATA%`, `%ProgramFiles(x86)%`.
Links and junctions are never followed, and files in use are skipped.
