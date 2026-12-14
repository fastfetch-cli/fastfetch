# Logo aliases

Fastfetch can resolve a short logo name from an application-managed directory when `FASTFETCH_LOGO_ALIAS_DIR` is set. In `auto` logo mode, `fastfetch --logo Sol` searches for `sol.png`, then `sol.txt`. Matching is case-insensitive. A matching alias takes precedence over a built-in logo with the same name; with the environment variable unset, logo resolution is unchanged.

Only ASCII letters, digits, `_` and `-` are accepted in alias names. Names with path separators, dots, or other punctuation continue through Fastfetch's existing built-in and file-path handling. PNG is preferred when both files exist. The resolved path is passed through the normal logo renderer, preserving Fastfetch's terminal protocol detection and text fallback behavior. Explicit `--logo-type` settings are not changed by alias lookup.

The caller should use `--logo-type auto` (the default) for aliases. To leave the installed system's default logo unchanged, use a configured file path as the normal `logo.source`, and pass an alias explicitly on the command line when needed.
