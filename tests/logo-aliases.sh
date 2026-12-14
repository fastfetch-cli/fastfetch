#!/usr/bin/env bash
set -euo pipefail

fastfetch_bin=${1:?usage: logo-aliases.sh /path/to/fastfetch}
fastfetch_bin=$(realpath "$fastfetch_bin")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

printf 'ALIAS_SUNSHINEOS_TEXT\n' > "$tmp/sunshineos.txt"
printf 'ALIAS_SOL_TEXT\n' > "$tmp/sol.txt"
# An invalid PNG is enough to confirm the resolver prefers PNG to TXT; the
# logo renderer then falls back normally when it cannot decode the image.
printf 'not a png\n' > "$tmp/sol.png"

run() {
    FASTFETCH_LOGO_ALIAS_DIR="$tmp" "$fastfetch_bin" "$@" --structure Title --pipe --show-errors
}

run --logo-type auto --logo SunshineOS > "$tmp/sunshineos.out" 2> "$tmp/sunshineos.err"
grep -q 'ALIAS_SUNSHINEOS_TEXT' "$tmp/sunshineos.out"
! grep -q 'ALIAS_SUNSHINEOS_TEXT' "$tmp/sunshineos.err"

run --logo-type auto --logo sOL > "$tmp/sol.out" 2> "$tmp/sol.err"
! grep -q 'ALIAS_SOL_TEXT' "$tmp/sol.out"
grep -q 'not a png' "$tmp/sol.out"

# Explicit builtin mode and a builtin with no matching alias retain upstream behavior.
run --logo-type builtin --logo SunshineOS > "$tmp/builtin.out" 2> "$tmp/builtin.err"
! grep -q 'ALIAS_SUNSHINEOS_TEXT' "$tmp/builtin.out"

# Unsafe names cannot escape the alias directory. The command still follows
# Fastfetch's normal missing-logo fallback and exits successfully.
run --logo-type auto --logo ../sunshineos > "$tmp/traversal.out" 2> "$tmp/traversal.err"
! grep -q 'ALIAS_SUNSHINEOS_TEXT' "$tmp/traversal.out"

# Missing aliases and an unset alias directory are ordinary upstream fallback cases.
run --logo-type auto --logo MissingSun > "$tmp/missing.out" 2> "$tmp/missing.err"
env -u FASTFETCH_LOGO_ALIAS_DIR "$fastfetch_bin" --logo-type auto --logo SunshineOS --structure Title --pipe > "$tmp/unset.out" 2> "$tmp/unset.err"
! grep -q 'ALIAS_SUNSHINEOS_TEXT' "$tmp/missing.out" "$tmp/unset.out"
run > "$tmp/default.out" 2> "$tmp/default.err"
! grep -q 'ALIAS_' "$tmp/default.out"

# Deterministic generated names exercise normalization and misses.
for i in $(seq 1 32); do
    name="random_${i}"
    printf 'ALIAS_RANDOM_%s\n' "$i" > "$tmp/${name}.txt"
    run --logo-type auto --logo "${name^^}" > "$tmp/random.out" 2> "$tmp/random.err"
    grep -q "ALIAS_RANDOM_${i}" "$tmp/random.out"
done

echo 'logo alias tests passed'
