#!/bin/sh
# sysage - Detect system install date and display age
# For use with fastfetch's Command module:
#   { "type": "command", "key": "System Age", "text": "sysage" }
#
# Supports Linux, macOS, FreeBSD, DragonFly BSD.
# SPDX-License-Identifier: MIT

LINUX_EPOCH=685065600  # 1991-09-17, birth of Linux

# get_birth_time <path>
# Prints inode birth time (seconds since epoch) or nothing.
get_birth_time() {
    case "$(uname -s)" in
        Linux)   ts=$(stat -c '%W' "$1" 2>/dev/null) ;;
        Darwin)  ts=$(stat -f '%B' "$1" 2>/dev/null) ;;
        FreeBSD|DragonFly) ts=$(stat -f '%B' "$1" 2>/dev/null) ;;
        *)       return ;;
    esac
    case "$ts" in
        ''|0|-1) return ;;
    esac
    echo "$ts"
}

# get_mtime <path>
# Prints file modification time (seconds since epoch) or nothing.
get_mtime() {
    case "$(uname -s)" in
        Linux)   ts=$(stat -L -c '%Y' "$1" 2>/dev/null) ;;
        *)       ts=$(stat -L -f '%m' "$1" 2>/dev/null) ;;
    esac
    [ -n "$ts" ] && [ "$ts" -gt 0 ] 2>/dev/null && echo "$ts"
}

# update_oldest <ts>
# Updates $oldest if ts is valid and older.
update_oldest() {
    _ts=$1
    [ -z "$_ts" ] && return
    [ "$_ts" -gt "$LINUX_EPOCH" ] 2>/dev/null || return
    [ "$_ts" -le "$_now" ] 2>/dev/null || return
    if [ -z "$oldest" ] || [ "$_ts" -lt "$oldest" ]; then
        oldest=$_ts
    fi
}

# format_age <seconds_elapsed> <install_epoch>
format_age() {
    _elapsed=$1
    _install_epoch=$2

    _days=$((_elapsed / 86400))
    _years=$((_days / 365))
    _rem=$((_days % 365))
    _months=$((_rem / 30))
    _days_left=$((_rem % 30))

    # Format install date as YYYY-MM-DD
    if date -d "@$_install_epoch" +%Y-%m-%d >/dev/null 2>&1; then
        _date_fmt=$(date -d "@$_install_epoch" +%Y-%m-%d)
    else
        _date_fmt=$(date -r "$_install_epoch" +%Y-%m-%d 2>/dev/null || echo "unknown")
    fi

    _plural() {
        if [ "$1" -eq 1 ]; then
            printf '1 %s' "$2"
        else
            printf '%d %ss' "$1" "$2"
        fi
    }

    if [ "$_years" -gt 0 ]; then
        if [ "$_months" -gt 0 ]; then
            printf '%s, %s, %s (since %s)\n' \
                "$(_plural "$_years" year)" "$(_plural "$_months" month)" \
                "$(_plural "$_days_left" day)" "$_date_fmt"
        else
            printf '%s, %s (since %s)\n' \
                "$(_plural "$_years" year)" "$(_plural "$_days_left" day)" "$_date_fmt"
        fi
    elif [ "$_months" -gt 0 ]; then
        printf '%s, %s (since %s)\n' \
            "$(_plural "$_months" month)" "$(_plural "$_days_left" day)" "$_date_fmt"
    else
        printf '%s (since %s)\n' "$(_plural "$_days" day)" "$_date_fmt"
    fi
}

# Main
_now=$(date +%s)
oldest=""

# Probe candidates — inline, no subshell
case "$(uname -s)" in
    Linux)
        for _p in /etc/machine-id /etc/hostname /etc/localtime \
                  /var/log/installer /var/log/installer/syslog \
                  /var/log/anaconda /; do
            update_oldest "$(get_birth_time "$_p")"
            update_oldest "$(get_mtime "$_p")"
        done
        ;;
    Darwin)
        for _p in /var/db/.AppleSetupDone /var/db/receipts \
                  /private/var/db/.AppleSetupDone \
                  /System/Library/CoreServices/SystemVersion.plist; do
            update_oldest "$(get_birth_time "$_p")"
            update_oldest "$(get_mtime "$_p")"
        done
        ;;
    FreeBSD|DragonFly)
        for _p in /entropy /etc/hostid /etc/rc.conf; do
            update_oldest "$(get_birth_time "$_p")"
            update_oldest "$(get_mtime "$_p")"
        done
        ;;
    *)
        printf 'Unsupported platform: %s\n' "$(uname -s)" >&2
        exit 1
        ;;
esac

if [ -z "$oldest" ]; then
    echo "Unknown"
    exit 1
fi

if [ "$oldest" -gt "$_now" ]; then
    echo "Unknown"
    exit 1
fi

_elapsed=$((_now - oldest))
format_age "$_elapsed" "$oldest"
