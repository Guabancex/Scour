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

## CleanerML (.xml) files

Scour also reads cleaners written in CleanerML, the open XML format for cleaning rules. Put `.xml`
files in your rules folder (Settings → **Open my rules folder**, which is `%LOCALAPPDATA%\Scour\cleaners`).
They appear under **Community**, unticked.

Example:

```xml
<cleaner id="myapp" os="windows">
  <label>My App</label>
  <var name="base">
    <value>%LocalAppData%\MyApp</value>
    <value>%AppData%\MyApp</value>
  </var>
  <option id="cache">
    <label>Cache</label>
    <description>Temporary files the app rebuilds.</description>
    <action command="delete" search="walk.files" path="$$base$$\Cache"/>
    <action command="delete" search="glob" path="$$base$$\Logs\*.log"/>
  </option>
</cleaner>
```

What Scour supports, so nothing is deleted by guesswork:

| Part | Supported |
|---|---|
| `command` | `delete`. `winreg` actions are ignored. Any other command (truncate, ini, json, sqlite.vacuum…) skips that option |
| `search` | `file`, `glob`, `walk.files`, `walk.all`, `walk.top`. `deep` skips the option (use Deep Scan instead) |
| Filters | `regex`, `nregex`, `wholeregex`, `nwholeregex`, `type="d"` and `[0-9]`-style patterns skip the option |
| Paths | `~`, `%VAR%`, `$VAR`, `${VAR}`, `$$var$$` multi-value variables, `$$ProgramFiles$$` |
| `os` | On `cleaner`, `option`, `action` and `value`: only `windows` (or none) is used |
| `warning` | The option is only usable in Expert mode |

An option only appears if one of its folders exists on this PC, and it may never empty a whole
top-level folder such as your user folder, Documents or Windows.
