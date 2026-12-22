# Logo Review Guide

This document describes how logo pull requests are reviewed and lists the checks applied to logo additions. The general contribution rules are in [CONTRIBUTING.md](CONTRIBUTING.md); the logo walkthrough there remains authoritative for how to add a logo.

## Review workflow

- Review logo PRs in small batches and report each batch to the maintainer before moving on.
- For each PR, post one English comment with two parts:
  1. **Distribution assessment** - facts about the distribution: repository metrics, age, activity, release history and nature of the project.
  2. **CONTRIBUTING.md compliance** - facts about the PR against the logo walkthrough and the PR rules.
- Comments are neutral and factual. They describe the distribution and list any deviation from the rules; they do not contain change requests, approval decisions or other suggestions.
- Verify facts against the PR diff, the linked Logo Request issue, the upstream repository (GitHub / GitLab API) and the official website.

## Evaluating the distribution

Record the following for each distribution:

- Public repository URL, stars, forks, contributors and commit count
- Repository creation date, last push date, release count and latest release
- Nature of the project: Linux distribution, independent operating system, device firmware, personal configuration, etc.
- `ID` and `ID_LIKE` from `/etc/os-release`

Preference is given to well-known distributions with many stars, frequent maintenance and a long development history. A new distro logo requires a stable release; the Logo Request checklist item "My distro has reached a stable state (out of beta, alpha, RC)" must be checked.

## Logo file rules

- Path: `src/logo/ascii/<first-letter>/<distro>.txt`
- The file is plain text art. Unicode characters, including Braille patterns, are allowed.
- Size must be smaller than 50x20 characters (W x H).
- No trailing whitespace.
- No trailing newline at the end of the file (`.editorconfig` sets `insert_final_newline = false` for `*.txt`).
- `$1` ... `$9` placeholders are optional: fastfetch implicitly prepends `$1` at the start of every logo. For a monochrome logo, adding a leading `$1` is not recommended.
- `$$` is a literal `$`; at most 9 colors are supported.

## Registration rules

- Edit `src/logo/ascii/<first-letter>.inc`.
- A new logo uses exactly one name: the `ID` from `/etc/os-release` (or `NAME` if the ID cannot distinguish it).
- Do not add names that differ only by case.
- `colors` is positional. Named colors and 256-color codes are preferred; `FF_COLOR_FG_RGB` is not recommended because of raw TTY compatibility.
- Variants use `.type`: `FF_LOGO_LINE_TYPE_SMALL_BIT` for small logos, `FF_LOGO_LINE_TYPE_ALTER_BIT` for alternate logos. Alternate logos are never selected by automatic detection.

## Issue, PR and commit rules

- A Logo Request issue is required and must be linked with `Closes #1234`; all items in the issue checklist must be checked.
- The PR template must be filled: Summary, Related issue, Changes, Screenshots (required for visual changes) and Checklist (`[x]`, not `[+]` or `[✓]`).
- `CHANGELOG.md` must have an entry under the topmost unreleased heading (`# Unreleased`).
- Commit messages follow `<Scope>[ (Platform)]: <third-person singular verb> <object>`, using the `Logo (Builtin)` scope for built-in logos.
- A logo PR should only touch the logo file, its `.inc` registry entry and `CHANGELOG.md`. Detection, module or other code changes belong in a separate PR.

## Compliance checklist

| Item | Requirement |
|---|---|
| Logo Request issue | Linked with `Closes #...`; checklist complete, including stable release |
| File path | `src/logo/ascii/<letter>/<name>.txt` |
| Size | Smaller than 50x20 |
| Characters | Plain text; Unicode and Braille allowed |
| Placeholders | Optional; monochrome logos should not add a leading `$1` |
| Trailing whitespace | None |
| Final newline | None |
| Names | Exactly one name matching the os-release `ID`; no case-only duplicates |
| Colors | Positional; RGB not recommended |
| Variants | Marked with `SMALL_BIT` / `ALTER_BIT` |
| CHANGELOG.md | Entry under `# Unreleased` |
| PR template | Summary, Related issue, Changes, Screenshots, Checklist filled |
| Commit message | `<Scope>: <third-person singular verb> ...` |
| Scope | Logo file, `.inc` entry and CHANGELOG only |
