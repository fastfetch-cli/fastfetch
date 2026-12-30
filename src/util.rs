//! Small filesystem and formatting helpers shared by all modules.

use std::path::Path;

/// Reads a whole file into a String, returning None when it cannot be read.
pub fn read_file(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// ffSettingsGetAndroidProperty: one bionic system property, read through
/// the android_system_properties crate (which performs the same
/// __system_property_get internally). Empty values count as missing,
/// matching upstream's len <= 0 check. Android only.
#[cfg(target_os = "android")]
pub fn android_property(name: &str) -> Option<String> {
    use std::sync::OnceLock;
    static PROPS: OnceLock<android_system_properties::AndroidSystemProperties> = OnceLock::new();
    PROPS
        .get_or_init(android_system_properties::AndroidSystemProperties::new)
        .get(name)
        .filter(|value| !value.is_empty())
}

/// Reads a file and returns its trimmed contents, or None when unreadable or empty.
pub fn read_trimmed(path: &str) -> Option<String> {
    read_file(path)
        .map(|content| content.trim().to_string())
        .filter(|content| !content.is_empty())
}

/// Reads a file relative to a directory (used for /sys entries), trimmed.
pub fn read_trimmed_in(dir: &Path, file: &str) -> Option<String> {
    read_trimmed(dir.join(file).to_str()?)
}

/// Returns the first line of a string.
pub fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("")
}

/// Parses `KEY=VALUE` lines (os-release style) into pairs; strips quotes from values.
pub fn parse_kv(content: &str) -> Vec<(&str, &str)> {
    content
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            if key.trim().is_empty() {
                return None;
            }
            Some((key.trim(), value.trim().trim_matches('"')))
        })
        .collect()
}

/// Parses a `KEY: value` line (cpuinfo/meminfo style), stripping surrounding whitespace.
pub fn parse_colon_line(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once(':')?;
    Some((key.trim(), value.trim()))
}

fn read_u16_at(data: &[u8], at: usize, little: bool) -> Option<u16> {
    let raw = data.get(at..at + 2)?;
    Some(if little { u16::from_le_bytes(raw.try_into().ok()?) } else { u16::from_be_bytes(raw.try_into().ok()?) })
}

fn read_u32_at(data: &[u8], at: usize, little: bool) -> Option<u32> {
    let raw = data.get(at..at + 4)?;
    Some(if little { u32::from_le_bytes(raw.try_into().ok()?) } else { u32::from_be_bytes(raw.try_into().ok()?) })
}

fn read_u64_at(data: &[u8], at: usize, little: bool) -> Option<u64> {
    let raw = data.get(at..at + 8)?;
    Some(if little { u64::from_le_bytes(raw.try_into().ok()?) } else { u64::from_be_bytes(raw.try_into().ok()?) })
}

/// The allocatable `.rodata*` sections of an ELF binary (where version
/// strings live); None when the file is not a parseable ELF, in which
/// case callers fall back to scanning the whole file.
fn elf_rodata_sections(data: &[u8]) -> Option<Vec<&[u8]>> {
    if !data.starts_with(b"\x7fELF") {
        return None;
    }
    let little = data.get(5) == Some(&1);
    let is64 = data.get(4) == Some(&2);
    let (shoff, shentsize, shnum, shstrndx) = if is64 {
        (
            read_u64_at(data, 0x28, little)? as usize,
            read_u16_at(data, 0x3A, little)? as usize,
            read_u16_at(data, 0x3C, little)? as usize,
            read_u16_at(data, 0x3E, little)? as usize,
        )
    } else {
        (
            read_u32_at(data, 0x20, little)? as usize,
            read_u16_at(data, 0x2E, little)? as usize,
            read_u16_at(data, 0x30, little)? as usize,
            read_u16_at(data, 0x32, little)? as usize,
        )
    };
    if shoff == 0 || shnum == 0 || shstrndx >= shnum {
        return None;
    }
    let section = |index: usize| -> Option<(&[u8], usize, usize)> {
        let base = shoff.checked_add(index.checked_mul(shentsize)?)?;
        let (name, offset, size) = if is64 {
            (
                read_u32_at(data, base, little)? as usize,
                read_u64_at(data, base + 0x18, little)? as usize,
                read_u64_at(data, base + 0x20, little)? as usize,
            )
        } else {
            (
                read_u32_at(data, base, little)? as usize,
                read_u32_at(data, base + 0x10, little)? as usize,
                read_u32_at(data, base + 0x14, little)? as usize,
            )
        };
        Some((data.get(offset..offset.checked_add(size)?)?, name, offset))
    };
    let (_, _, strtab_offset) = section(shstrndx)?;
    let strtab = data.get(strtab_offset..)?;
    let section_name = |name: usize| -> Option<&str> {
        let end = strtab.get(name..)?.iter().position(|&b| b == 0)? + name;
        std::str::from_utf8(strtab.get(name..end)?).ok()
    };
    let mut sections = Vec::new();
    for index in 0..shnum {
        let (bytes, name, _) = section(index)?;
        if section_name(name)?.starts_with(".rodata") && !bytes.is_empty() {
            sections.push(bytes);
        }
    }
    (!sections.is_empty()).then_some(sections)
}

/// ffBinaryExtractStrings: scan a binary's NUL-separated strings and let
/// `extract` pull a value out of the first long-enough match.
/// ELF files are scanned through their `.rodata*` sections (fastfetch's
/// approach), which skips the bulk of the file.
pub fn binary_extract_strings(
    path: &str,
    min_len: usize,
    extract: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let data = std::fs::read(path).ok()?;
    match elf_rodata_sections(&data) {
        Some(sections) => sections.into_iter().find_map(|section| scan_strings(section, min_len, &extract)),
        None => scan_strings(&data, min_len, &extract),
    }
}

fn scan_strings(data: &[u8], min_len: usize, extract: &impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut offset = 0;
    while offset < data.len() {
        if data[offset] == 0 {
            offset += 1;
            continue;
        }
        let end = data[offset..].iter().position(|&b| b == 0).map(|pos| offset + pos).unwrap_or(data.len());
        if end - offset >= min_len
            && let Ok(line) = std::str::from_utf8(&data[offset..end])
            && let Some(value) = extract(line)
        {
            return Some(value);
        }
        offset = end.max(offset + 1);
    }
    None
}

/// Names of all processes visible in /proc (comm values, truncated to 15
/// characters by the kernel). Shared by the wm and lm modules.
/// fastfetch's ffParsePropLinePointer for one line: matches `start` against
/// the line case-insensitively with flexible whitespace (whitespace in the
/// query matches any amount, even none), then returns the remainder
/// unquoted and space-trimmed.
pub fn parse_prop_line<'a>(line: &'a str, start: &str) -> Option<&'a str> {
    let mut rest = line.trim_start_matches([' ', '\t']);
    let mut start = start;
    let mut last_matched: Option<char> = None;

    while let Some(pattern) = start.chars().next() {
        if pattern == ' ' || pattern == '\t' {
            start = start.trim_start_matches([' ', '\t']);
            rest = rest.trim_start_matches([' ', '\t']);
            continue;
        }
        let actual = rest.chars().next()?;
        if !actual.eq_ignore_ascii_case(&pattern) {
            return None;
        }
        last_matched = Some(actual);
        rest = &rest[actual.len_utf8()..];
        start = &start[pattern.len_utf8()..];
    }

    // XML lines end their value at the next '<'; otherwise quoted values
    // end at the closing quote, plain ones at end of line.
    let mut value_end = '\n';
    if last_matched == Some('>') {
        value_end = '<';
    }
    rest = rest.trim_start_matches([' ', '\t']);
    if let Some(quote @ ('"' | '\'')) = rest.chars().next() {
        value_end = quote;
        rest = &rest[quote.len_utf8()..];
    }

    let mut end = rest.len();
    if let Some(position) = rest.find(value_end) {
        end = end.min(position);
    }
    if let Some(position) = rest.find('\n') {
        end = end.min(position);
    }
    if let Some(position) = rest.find("\r\n") {
        end = end.min(position);
    }
    Some(rest[..end].trim_end_matches(' '))
}

/// Reads a property file and returns the (last-occurrence-wins) value for
/// each query key, fastfetch's ffParsePropFileValues. Returns an empty map
/// when the file is unreadable; keys with no match are absent.
/// Reads a property file, filling unset slots for the given query keys,
/// fastfetch's ffParsePropFileValues: only unset-at-entry slots are filled
/// and the last matching occurrence in the file wins. Returns false when the
/// file is unreadable.
pub fn parse_prop_file(path: &Path, queries: &mut [(&'static str, &mut Option<String>)]) -> bool {
    let Some(content) = std::fs::read_to_string(path).ok() else {
        return false;
    };

    for (key, slot) in queries.iter_mut() {
        if slot.is_some() {
            continue;
        }
        for line in content.lines() {
            if let Some(value) = parse_prop_line(line, key) {
                **slot = Some(value.to_string());
            }
        }
    }
    true
}

/// fastfetch's ffParsePropFileConfigValues: read a file under each config
/// dir, stopping when all queries are set. Returns whether any file was
/// found alongside the values.
pub fn parse_props_in_config_dirs(
    relative: &str,
    queries: &[&'static str],
) -> (bool, Vec<Option<String>>) {
    let mut values: Vec<Option<String>> = vec![None; queries.len()];
    let mut found = false;
    for dir in config_dirs() {
        let mut pairs: Vec<(&'static str, &mut Option<String>)> = queries
            .iter()
            .zip(values.iter_mut())
            .map(|(query, value)| (*query, value))
            .collect();
        if parse_prop_file(&dir.join(relative), &mut pairs) {
            found = true;
        }
        if values.iter().all(Option::is_some) {
            break;
        }
    }
    (found, values)
}

/// XDG config dirs in fastfetch's order: XDG_CONFIG_HOME, ~/.config, $HOME,
/// XDG_CONFIG_DIRS, /etc/xdg and /etc.
pub fn config_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        dirs.push(std::path::PathBuf::from(dir));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = std::path::PathBuf::from(home);
        dirs.push(home.join(".config"));
        dirs.push(home.clone());
    }
    if let Some(list) = std::env::var_os("XDG_CONFIG_DIRS") {
        dirs.extend(std::env::split_paths(&list));
    }
    dirs.push(std::path::PathBuf::from("/etc/xdg"));
    dirs.push(std::path::PathBuf::from("/etc"));
    dirs
}

/// XDG data dirs in fastfetch's order: XDG_DATA_HOME, ~/.local/share, $HOME,
/// XDG_DATA_DIRS, /usr/local/share and /usr/share.
pub fn data_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(std::path::PathBuf::from(dir));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = std::path::PathBuf::from(home);
        dirs.push(home.join(".local/share"));
        dirs.push(home.clone());
    }
    if let Some(list) = std::env::var_os("XDG_DATA_DIRS") {
        dirs.extend(std::env::split_paths(&list));
    }
    dirs.push(std::path::PathBuf::from("/usr/local/share"));
    dirs.push(std::path::PathBuf::from("/usr/share"));
    dirs
}

/// Unquotes a gdbus-rendered string, undoing the \' and \\ escapes the
/// renderer emits; non-strings pass through.
pub fn unquote(text: &str) -> String {
    let Some(inner) = text.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) else {
        return text.to_string();
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some(e @ ('\\' | '\'')) => out.push(e),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                },
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// ffDBusGetString-from-rendered-text: strings unquoted; arrays of strings
/// joined with ", "; anything else passes through.
pub fn string_value(text: &str) -> String {
    if let Some(inner) = text.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return split_top_level(inner)
            .iter()
            .map(|item| unquote(item))
            .collect::<Vec<_>>()
            .join(", ");
    }
    unquote(text)
}

/// Splits rendered container bodies on top-level ", " (outside quotes and
/// nested parens/brackets/braces), honoring backslash escapes.
pub fn split_top_level(text: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    let mut start = 0usize;
    for (i, c) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '\'' {
                in_string = false;
            }
            continue;
        }
        match c {
            '\'' => in_string = true,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                items.push(text[start..i].trim().to_string());
                start = i + 1;
            },
            _ => {},
        }
    }
    let last = text[start..].trim();
    if !last.is_empty() {
        items.push(last.to_string());
    }
    items
}

/// Splits a rendered dict entry `'key': value` at the first top-level ": "
/// (keys are quoted strings, so their colons sit inside quotes).
pub fn split_pair(item: &str) -> Option<(&str, &str)> {
    let pos = item.find("': ")?;
    Some((&item[..pos + 1], &item[pos + 3..]))
}

/// The (key, value) pairs of a rendered `{ 'k': v, ... }` dict body.
pub fn dict_entries(text: &str) -> Vec<(String, String)> {
    let Some(inner) = text.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
        return Vec::new();
    };
    split_top_level(inner)
        .iter()
        .filter_map(|item| split_pair(item).map(|(k, v)| (unquote(k), v.to_string())))
        .collect()
}

/// Local civil date-time from an epoch second, in the process timezone.
pub(crate) struct LocalDateTime {
    pub(crate) year: i64,
    pub(crate) month: u32,
    pub(crate) day: u32,
    pub(crate) hour: u32,
    pub(crate) minute: u32,
    pub(crate) second: u32,
    pub(crate) gmtoff: i32,
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
/// Out-of-range days overflow linearly, matching mktime normalization
/// (Feb 29 in a non-leap year is Mar 1).
pub(crate) fn days_from_civil(year: i64, month: u32, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of days_from_civil: (year, month, day) for a day count.
fn civil_from_days(z_in: i64) -> (i64, u32, u32) {
    let z = z_in + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { (mp + 3) as u32 } else { (mp - 9) as u32 };
    (if month <= 2 { y + 1 } else { y }, month, day)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// One POSIX TZ rule day specification plus its time of day in seconds
/// (may fall outside 0..86400, like POSIX allows).
#[derive(Clone)]
enum TzRuleDay {
    MonthWeek { month: u32, week: u32, weekday: u32 },
    JulianNoLeap(u32),
    JulianLeap(u32),
}

#[derive(Clone)]
struct TzRule {
    day: TzRuleDay,
    secs_of_day: i64,
}

#[derive(Clone)]
struct PosixTz {
    std_name: String,
    std_offset: i32,
    dst_name: Option<String>,
    dst_offset: i32,
    start: Option<TzRule>,
    end: Option<TzRule>,
}

/// Parse a POSIX TZ string such as EST5EDT,M3.2.0/2,M11.1.0/2. Offsets in
/// the string are the POSIX kind (added to local time to get UTC), so the
/// stored values are their negation (offset from UTC).
fn parse_posix_tz(text: &str) -> Option<PosixTz> {
    let bytes = text.as_bytes();
    let mut pos = 0usize;
    let parse_name = |pos: &mut usize| -> Option<String> {
        if bytes.get(*pos) == Some(&b'<') {
            let end = text[*pos..].find('>')? + *pos;
            let name = text[*pos + 1..end].to_string();
            *pos = end + 1;
            Some(name)
        } else {
            let start = *pos;
            while bytes.get(*pos).is_some_and(|b| b.is_ascii_alphabetic()) {
                *pos += 1;
            }
            if *pos - start < 3 {
                return None;
            }
            Some(text[start..*pos].to_string())
        }
    };
    let parse_number = |pos: &mut usize| -> Option<u32> {
        let start = *pos;
        let mut value: u32 = 0;
        while bytes.get(*pos).is_some_and(|b| b.is_ascii_digit()) {
            value = value.checked_mul(10)?.checked_add(u32::from(bytes[*pos] - b'0'))?;
            *pos += 1;
        }
        if *pos == start { None } else { Some(value) }
    };
    // POSIX offset: [+-]hh[:mm[:ss]], stored negated (offset from UTC).
    let parse_offset = |pos: &mut usize| -> Option<i32> {
        let mut sign = 1i64;
        if bytes.get(*pos) == Some(&b'-') {
            sign = -1;
            *pos += 1;
        } else if bytes.get(*pos) == Some(&b'+') {
            *pos += 1;
        }
        let hours = parse_number(pos)? as i64;
        let mut total = hours * 3600;
        if bytes.get(*pos) == Some(&b':') {
            *pos += 1;
            total += parse_number(pos)? as i64 * 60;
            if bytes.get(*pos) == Some(&b':') {
                *pos += 1;
                total += parse_number(pos)? as i64;
            }
        }
        i32::try_from(-sign * total).ok()
    };
    let std_name = parse_name(&mut pos)?;
    let std_offset = parse_offset(&mut pos)?;
    if pos >= bytes.len() {
        return Some(PosixTz { std_name, std_offset, dst_name: None, dst_offset: std_offset, start: None, end: None });
    }
    let dst_name = parse_name(&mut pos)?;
    let mut dst_offset = std_offset + 3600;
    if pos < bytes.len() && bytes[pos] != b',' {
        dst_offset = parse_offset(&mut pos)?;
    }
    let parse_rule = |pos: &mut usize| -> Option<TzRule> {
        if bytes.get(*pos) == Some(&b',') {
            *pos += 1;
        }
        let day = if bytes.get(*pos) == Some(&b'M') {
            *pos += 1;
            let month = parse_number(pos)?;
            if bytes.get(*pos) != Some(&b'.') { return None; }
            *pos += 1;
            let week = parse_number(pos)?;
            if bytes.get(*pos) != Some(&b'.') { return None; }
            *pos += 1;
            let weekday = parse_number(pos)?;
            TzRuleDay::MonthWeek { month, week, weekday }
        } else if bytes.get(*pos) == Some(&b'J') {
            *pos += 1;
            TzRuleDay::JulianNoLeap(parse_number(pos)?)
        } else {
            TzRuleDay::JulianLeap(parse_number(pos)?)
        };
        let mut secs_of_day = 7200i64;
        if bytes.get(*pos) == Some(&b'/') {
            *pos += 1;
            secs_of_day = -(parse_offset(pos)? as i64);
        }
        Some(TzRule { day, secs_of_day })
    };
    let (start, end) = if pos < bytes.len() {
        let start = parse_rule(&mut pos)?;
        let end = parse_rule(&mut pos)?;
        (Some(start), Some(end))
    } else {
        // DST name without rules: tzcode default US rules.
        let start = TzRule { day: TzRuleDay::MonthWeek { month: 3, week: 2, weekday: 0 }, secs_of_day: 7200 };
        let end = TzRule { day: TzRuleDay::MonthWeek { month: 11, week: 1, weekday: 0 }, secs_of_day: 7200 };
        (Some(start), Some(end))
    };
    Some(PosixTz { std_name, std_offset, dst_name: Some(dst_name), dst_offset, start, end })
}

/// Epoch second of a rule's transition in the given year, interpreting the
/// wall time with the offset in effect before the transition.
fn rule_transition_epoch(rule: &TzRule, year: i64, offset_before: i32) -> i64 {
    let days = match rule.day {
        TzRuleDay::MonthWeek { month, week, weekday } => {
            let first = days_from_civil(year, month, 1);
            // Weekday of the 1st: 1970-01-01 (day 0) was a Thursday (4).
            let first_wday = (first.rem_euclid(7) + 4).rem_euclid(7) as u32;
            let mut day = 1 + (weekday + 7 - first_wday) % 7 + (week.saturating_sub(1)) * 7;
            let month_days = days_from_civil(year, month + 1, 1) - first;
            if i64::from(day) > month_days {
                day -= 7;
            }
            first + i64::from(day) - 1
        },
        TzRuleDay::JulianNoLeap(n) => {
            let jan1 = days_from_civil(year, 1, 1);
            let extra = if is_leap_year(year) && n > 59 { 1 } else { 0 };
            jan1 + i64::from(n) - 1 + extra
        },
        TzRuleDay::JulianLeap(n) => days_from_civil(year, 1, 1) + i64::from(n),
    };
    days * 86_400 + rule.secs_of_day - i64::from(offset_before)
}

/// (offset, is_dst, abbrev) of a POSIX rule at an epoch second.
fn posix_offset_at(rule: &PosixTz, epoch: i64) -> (i32, bool, String) {
    let (Some(start), Some(end)) = (&rule.start, &rule.end) else {
        return (rule.std_offset, false, rule.std_name.clone());
    };
    let approx_year = civil_from_days((epoch + i64::from(rule.std_offset)).div_euclid(86_400)).0;
    let mut best: Option<(i64, bool)> = None;
    for year in [approx_year - 1, approx_year, approx_year + 1] {
        for (when, is_dst) in [
            (rule_transition_epoch(start, year, rule.std_offset), true),
            (rule_transition_epoch(end, year, rule.dst_offset), false),
        ] {
            if when <= epoch && best.is_none_or(|(at, _)| when > at) {
                best = Some((when, is_dst));
            }
        }
    }
    match best {
        Some((_, true)) => (rule.dst_offset, true, rule.dst_name.clone().unwrap_or_default()),
        _ => (rule.std_offset, false, rule.std_name.clone()),
    }
}

/// Parsed TZif data (v1 or the 64-bit block of v2/v3/v4).
struct TzInfo {
    transitions: Vec<(i64, usize)>,
    types: Vec<(i32, bool, usize)>,
    abbrev: Vec<u8>,
    footer: Option<PosixTz>,
}

fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    bytes.get(offset..offset + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Parse one TZif data block at `offset` (times are 4- or 8-byte BE).
/// Returns (info-without-footer, offset just past the block).
fn parse_tzif_block(bytes: &[u8], offset: usize, time_size: usize) -> Option<(TzInfo, usize)> {
    let timecnt = be_u32(bytes, offset + 32)? as usize;
    let typecnt = be_u32(bytes, offset + 36)? as usize;
    let charcnt = be_u32(bytes, offset + 40)? as usize;
    let leapcnt = be_u32(bytes, offset + 28)? as usize;
    let stdcnt = be_u32(bytes, offset + 24)? as usize;
    let utcnt = be_u32(bytes, offset + 20)? as usize;
    if typecnt == 0 || charcnt == 0 {
        return None;
    }
    let mut pos = offset + 44;
    let mut times = Vec::with_capacity(timecnt.min(4096));
    for _ in 0..timecnt {
        let raw = bytes.get(pos..pos + time_size)?;
        let value = if time_size == 8 {
            i64::from_be_bytes(raw.try_into().ok()?)
        } else {
            i64::from(i32::from_be_bytes(raw.try_into().ok()?))
        };
        times.push(value);
        pos += time_size;
    }
    let mut indices = Vec::with_capacity(times.len());
    for _ in 0..timecnt {
        indices.push(usize::from(*bytes.get(pos)?));
        pos += 1;
    }
    let mut types = Vec::with_capacity(typecnt.min(256));
    for _ in 0..typecnt {
        let raw = bytes.get(pos..pos + 6)?;
        let gmtoff = i32::from_be_bytes(raw[0..4].try_into().ok()?);
        types.push((gmtoff, raw[4] != 0, usize::from(raw[5])));
        pos += 6;
    }
    let abbrev = bytes.get(pos..pos + charcnt)?.to_vec();
    pos += charcnt + leapcnt * (time_size + 4) + stdcnt + utcnt;
    Some((TzInfo {
        transitions: times.into_iter().zip(indices).collect(),
        types,
        abbrev,
        footer: None,
    }, pos))
}

fn parse_tzif(bytes: &[u8]) -> Option<TzInfo> {
    if bytes.len() < 44 || &bytes[0..4] != b"TZif" {
        return None;
    }
    let version = bytes[4];
    if version == 0 {
        return parse_tzif_block(bytes, 0, 4).map(|(info, _)| info);
    }
    let (_, after_v1) = parse_tzif_block(bytes, 0, 4)?;
    let (mut info, after_v2) = parse_tzif_block(bytes, after_v1, 8)?;
    // Optional footer: newline, POSIX string, newline.
    if bytes.get(after_v2) == Some(&b'\n')
        && let Some(end) = bytes[after_v2 + 1..].iter().position(|b| *b == b'\n')
        && let Ok(text) = std::str::from_utf8(&bytes[after_v2 + 1..after_v2 + 1 + end])
        && !text.is_empty()
    {
        info.footer = parse_posix_tz(text);
    }
    Some(info)
}

fn tzif_offset_at(info: &TzInfo, epoch: i64) -> (i32, bool, String) {
    let abbrev_of = |index: usize| -> String {
        let start = info.types.get(index).map(|t| t.2).unwrap_or(0);
        let slice = info.abbrev.get(start..).unwrap_or(&[]);
        let end = slice.iter().position(|b| *b == 0).unwrap_or(slice.len());
        String::from_utf8_lossy(&slice[..end]).into_owned()
    };
    let type_at = |index: usize| -> (i32, bool, String) {
        match info.types.get(index) {
            Some((offset, is_dst, _)) => (*offset, *is_dst, abbrev_of(index)),
            None => (0, false, String::new()),
        }
    };
    if let Some(last) = info.transitions.last()
        && epoch >= last.0
        && let Some(footer) = &info.footer
    {
        return posix_offset_at(footer, epoch);
    }
    let mut chosen: Option<usize> = None;
    for (at, index) in &info.transitions {
        if *at <= epoch {
            chosen = Some(*index);
        } else {
            break;
        }
    }
    match chosen {
        Some(index) => type_at(index),
        None => {
            // Before the first transition: first non-DST type, else first.
            let index = info
                .types
                .iter()
                .position(|t| !t.1)
                .unwrap_or(0);
            type_at(index)
        },
    }
}

/// The process timezone: a parsed TZif file or POSIX rule, cached.
enum TzSource {
    Tzif(TzInfo),
    Posix(PosixTz),
    Utc,
}

fn tz_source() -> &'static TzSource {
    static SOURCE: std::sync::OnceLock<TzSource> = std::sync::OnceLock::new();
    SOURCE.get_or_init(|| {
        let from_file = |path: &std::path::Path| -> Option<TzSource> {
            let bytes = std::fs::read(path).ok()?;
            parse_tzif(&bytes).map(TzSource::Tzif)
        };
        let zoneinfo_dirs = ["/usr/share/zoneinfo", "/usr/share/lib/zoneinfo", "/system/usr/share/zoneinfo", "/data/misc/zoneinfo"];
        if let Ok(tz) = std::env::var("TZ")
            && !tz.is_empty()
        {
            let name = tz.strip_prefix(':').unwrap_or(&tz);
            if name.starts_with('/') {
                if let Some(source) = from_file(std::path::Path::new(name)) {
                    return source;
                }
            } else {
                for dir in zoneinfo_dirs {
                    if let Some(source) = from_file(&std::path::Path::new(dir).join(name)) {
                        return source;
                    }
                }
                if let Some(rule) = parse_posix_tz(name) {
                    return TzSource::Posix(rule);
                }
            }
            return TzSource::Utc;
        }
        from_file(std::path::Path::new("/etc/localtime")).unwrap_or(TzSource::Utc)
    })
}

fn offset_at(source: &TzSource, epoch: i64) -> (i32, bool, String) {
    match source {
        TzSource::Tzif(info) => tzif_offset_at(info, epoch),
        TzSource::Posix(rule) => posix_offset_at(rule, epoch),
        TzSource::Utc => (0, false, "UTC".to_string()),
    }
}

fn local_from_epoch_in(source: &TzSource, epoch: i64) -> LocalDateTime {
    let (offset, _is_dst, _abbrev) = offset_at(source, epoch);
    let local = epoch + i64::from(offset);
    let days = local.div_euclid(86_400);
    let secs = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    LocalDateTime {
        year,
        month,
        day,
        hour: (secs / 3600) as u32,
        minute: ((secs % 3600) / 60) as u32,
        second: (secs % 60) as u32,
        gmtoff: offset,
    }
}

/// Interpret a naive local wall-clock second count as an epoch second,
/// refining the guessed offset once (mktime semantics for ordinary times).
fn epoch_from_local_in(source: &TzSource, wall: i64) -> i64 {
    let (off1, _, _) = offset_at(source, wall);
    let guess = wall - i64::from(off1);
    let (off2, _, _) = offset_at(source, guess);
    if off2 == off1 {
        guess
    } else {
        wall - i64::from(off2)
    }
}

/// ffTimeToFullStr: "<date>T<time>.<millis><offset>" in the local zone.
pub fn time_to_full_str(msec: u64) -> String {
    if msec == 0 {
        return String::new();
    }
    let lt = local_from_epoch(msec / 1000);
    let offset = lt.gmtoff.unsigned_abs();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}{}{:02}{:02}",
        lt.year, lt.month, lt.day, lt.hour, lt.minute, lt.second, msec % 1000,
        if lt.gmtoff < 0 { '-' } else { '+' },
        offset / 3600,
        (offset % 3600) / 60,
    )
}

/// ffTimeToShortStr: "<date> <time>" in the local timezone.
pub fn time_to_short_str(msec: u64) -> String {
    if msec == 0 {
        return String::new();
    }
    let lt = local_from_epoch(msec / 1000);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        lt.year, lt.month, lt.day, lt.hour, lt.minute, lt.second,
    )
}

/// Local civil date-time for an epoch second in the process timezone.
pub fn local_from_epoch(epoch_secs: u64) -> LocalDateTime {
    local_from_epoch_in(tz_source(), epoch_secs as i64)
}

/// FFTimeGetAgeResult: the calendar age between two timestamps.
pub struct TimeAge {
    pub years: u32,
    pub days_of_year: u32,
    pub years_fraction: f64,
}

/// ffTimeGetAge: years count from the local calendar (decremented when the
/// anniversary has not passed yet), daysOfYear from the anniversary, and
/// yearsFraction divides elapsed seconds by the anniversary-year span,
/// with mktime-style normalization (Feb 29 anniversaries land on Mar 1).
/// Actual timestamps are compared rather than tm_yday, which ignores the
/// time of day and is shifted after February in leap years; the anniversary
/// is converted with DST determined for its own year.
pub fn time_get_age(birth_ms: u64, now_ms: u64) -> TimeAge {
    time_get_age_in(tz_source(), birth_ms, now_ms)
}

fn time_get_age_in(source: &TzSource, birth_ms: u64, now_ms: u64) -> TimeAge {
    let zero = TimeAge { years: 0, days_of_year: 0, years_fraction: 0.0 };
    if birth_ms == 0 || now_ms < birth_ms {
        return zero;
    }
    let birth_s = (birth_ms / 1000) as i64;
    let now_s = (now_ms / 1000) as i64;
    let birth = local_from_epoch_in(source, birth_s);
    let now = local_from_epoch_in(source, now_s);
    let mut years = now.year - birth.year;
    let anniversary_epoch = |year: i64| -> i64 {
        let days = days_from_civil(year, birth.month, i64::from(birth.day));
        let wall = days * 86_400
            + i64::from(birth.hour) * 3600
            + i64::from(birth.minute) * 60
            + i64::from(birth.second);
        epoch_from_local_in(source, wall)
    };
    let mut last = anniversary_epoch(birth.year + years);
    if last > now_s {
        years -= 1;
        last = anniversary_epoch(birth.year + years);
    }
    let next = anniversary_epoch(birth.year + years + 1);
    if next <= last || years < 0 {
        return zero;
    }
    let diff_s = (now_s - last) as u32;
    let days_of_year = diff_s / (24 * 60 * 60);
    let years_fraction = if next > last {
        f64::from(diff_s) / (next - last) as f64 + years as f64
    } else {
        years as f64
    };
    TimeAge { years: years as u32, days_of_year, years_fraction }
}

#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
/// ffMacsmcDetectTemperature: average the Apple Silicon SMC hwmon sensors.
/// CPU labels start with E/P plus a cluster number and "-cluster "; GPU
/// labels start with "GPU ".
pub fn macsmc_detect_temperature(hwmon_path: &str, gpu: bool) -> Option<f64> {
    let is_cpu_label = |label: &str| -> bool {
        let mut bytes = label.as_bytes();
        if !matches!(bytes.first(), Some(b'E' | b'P')) {
            return false;
        }
        bytes = &bytes[1..];
        while bytes.first().is_some_and(u8::is_ascii_digit) {
            bytes = &bytes[1..];
        }
        bytes.starts_with(b"-cluster ")
    };
    let hwmons = std::fs::read_dir(hwmon_path).ok()?;
    let mut total: i64 = 0;
    let mut count: u32 = 0;
    for hwmon in hwmons.flatten() {
        let name = hwmon.file_name();
        if !name.to_string_lossy().starts_with("hwmon") {
            continue;
        }
        let dir = hwmon.path();
        let Ok(sensor_name) = std::fs::read_to_string(dir.join("name")) else {
            continue;
        };
        if sensor_name.trim_end() != "macsmc_hwmon" {
            continue;
        }
        let Ok(sensors) = std::fs::read_dir(&dir) else {
            continue;
        };
        for sensor in sensors.flatten() {
            let file_name = sensor.file_name();
            let file_name = file_name.to_string_lossy();
            let Some(rest) = file_name.strip_prefix("temp") else {
                continue;
            };
            if !rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                continue;
            }
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let suffix = &rest[digits..];
            if suffix != "_label" {
                continue;
            }
            let Ok(label) = std::fs::read_to_string(sensor.path()) else {
                continue;
            };
            let matched = if gpu { label.starts_with("GPU ") } else { is_cpu_label(&label) };
            if !matched {
                continue;
            }
            let input_name = format!("temp{}_input", &rest[..digits]);
            let Ok(input) = std::fs::read_to_string(dir.join(input_name)) else {
                continue;
            };
            total += input.trim_end().parse::<i64>().unwrap_or(0);
            count += 1;
        }
    }
    (count > 0).then(|| total as f64 / (1000.0 * f64::from(count)))
}

/// The kernel escapes spaces and control characters in /proc device names
/// as \NNN octal triples; getmntent decodes them the same way.
pub fn decode_octal_escapes(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' && index + 3 < bytes.len() {
            let octal = std::str::from_utf8(&bytes[index + 1..index + 4]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(octal, 8) {
                out.push(value);
                index += 4;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// fnmatch without the FNM_PATHNAME flag: '*' and '?' wildcards only.
pub fn glob_match(pattern: &str, value: &str) -> bool {
    fn inner(p: &[u8], v: &[u8]) -> bool {
        match (p.first(), v.first()) {
            (None, None) => true,
            (Some(b'*'), _) => {
                for i in 0..=v.len() {
                    if inner(&p[1..], &v[i..]) {
                        return true;
                    }
                }
                false
            },
            (Some(b'?'), Some(_)) => inner(&p[1..], &v[1..]),
            (Some(c), Some(d)) if c == d => inner(&p[1..], &v[1..]),
            _ => false,
        }
    }
    inner(pattern.as_bytes(), value.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_kv_strips_quotes() {
        let os_release = "ID=arch\nNAME=\"Arch Linux\"\n\n# comment\nPRETTY_NAME=\"Arch Linux\"";
        let pairs = parse_kv(os_release);
        assert_eq!(pairs[0], ("ID", "arch"));
        assert_eq!(pairs[1], ("NAME", "Arch Linux"));
        assert_eq!(pairs.len(), 3);
    }

    #[test]
    fn parse_colon_line_trims() {
        assert_eq!(parse_colon_line("MemTotal :  1234 kB"), Some(("MemTotal", "1234 kB")));
        assert_eq!(parse_colon_line("no colon here"), None);
    }

    #[test]
    fn first_line_works() {
        assert_eq!(first_line("one\ntwo\n"), "one");
        assert_eq!(first_line(""), "");
    }

    #[test]
    fn parse_prop_line_matches_loosely() {
        assert_eq!(
            parse_prop_line("gtk-theme-name = Adwaita", "gtk-theme-name ="),
            Some("Adwaita")
        );
        assert_eq!(
            parse_prop_line("  GTK-Theme-Name=Adwaita-dark", "gtk-theme-name ="),
            Some("Adwaita-dark")
        );
        assert_eq!(
            parse_prop_line("gtk-font-name = \"Cantarell 11\"", "gtk-font-name ="),
            Some("Cantarell 11")
        );
        assert_eq!(
            parse_prop_line("gtk-font-name = 'Cantarell 11'", "gtk-font-name ="),
            Some("Cantarell 11")
        );
        assert_eq!(
            parse_prop_line("gtk-theme-name =  spaced   ", "gtk-theme-name ="),
            Some("spaced")
        );
        assert_eq!(parse_prop_line("Inherits=Breeze", "Inherits ="), Some("Breeze"));
        assert_eq!(parse_prop_line("Xcursor.theme:  Adwaita", "Xcursor.theme :"), Some("Adwaita"));
        assert_eq!(parse_prop_line("gtk-theme-name = CRLF\r\n", "gtk-theme-name ="), Some("CRLF"));
        assert_eq!(parse_prop_line("gtk-theme-name = foo\rbar\n", "gtk-theme-name ="), Some("foo\rbar"));
        assert_eq!(parse_prop_line("other-key = x", "gtk-theme-name ="), None);
    }

    #[test]
    fn parse_prop_file_last_occurrence_wins() {
        let name = format!("fastfetch-test-{}", std::process::id());
        let dir = [std::env::temp_dir(), std::path::PathBuf::from("/data/local/tmp")]
            .into_iter()
            .map(|base| base.join(&name))
            .find(|dir| std::fs::create_dir_all(dir).is_ok())
            .unwrap_or_else(|| panic!("could not create a temporary test directory"));
        let path = dir.join("settings.ini");
        std::fs::write(
            &path,
            "gtk-theme-name = First\ngtk-icon-theme-name = Icons\n# gtk-theme-name = comment\ngtk-theme-name = Last\n",
        )
        .unwrap_or_default();

        let mut theme = None;
        let mut icons = None;
        parse_prop_file(
            &path,
            &mut [
                ("gtk-theme-name =", &mut theme),
                ("gtk-icon-theme-name =", &mut icons),
            ],
        );
        assert_eq!(theme.as_deref(), Some("Last"));
        assert_eq!(icons.as_deref(), Some("Icons"));

        std::fs::remove_dir_all(&dir).unwrap_or_default();
    }

    #[test]
    fn civil_roundtrip_covers_leap_rules() {
        for (y, m, d) in [(1970i64, 1u32, 1u32), (2000, 2, 29), (2024, 2, 29), (1900, 3, 1), (2100, 3, 1), (2026, 12, 12)] {
            let days = days_from_civil(y, m, i64::from(d));
            assert_eq!(civil_from_days(days), (y, m, d), "{y}-{m}-{d}");
        }
        // Feb 29 in a non-leap year normalizes to Mar 1 (mktime behavior).
        assert_eq!(days_from_civil(2023, 2, 29), days_from_civil(2023, 3, 1));
    }

    #[test]
    fn posix_tz_offsets_and_dst_season() {
        let rule = parse_posix_tz("EST5EDT,M3.2.0/2,M11.1.0/2").unwrap_or_else(|| panic!("parse"));
        assert_eq!(rule.std_offset, -5 * 3600);
        assert_eq!(rule.dst_offset, -4 * 3600);
        // 2026-01-15T12:00Z is standard time; 2026-07-15T12:00Z is daylight.
        let winter = days_from_civil(2026, 1, 15) * 86_400 + 12 * 3600;
        let summer = days_from_civil(2026, 7, 15) * 86_400 + 12 * 3600;
        assert_eq!(posix_offset_at(&rule, winter), (-5 * 3600, false, "EST".to_string()));
        assert_eq!(posix_offset_at(&rule, summer), (-4 * 3600, true, "EDT".to_string()));
        // East-of-UTC zone without DST.
        let cet = parse_posix_tz("CET-1").unwrap_or_else(|| panic!("parse cet"));
        assert_eq!(posix_offset_at(&cet, winter).0, 3600);
    }

    #[test]
    fn posix_tz_southern_hemisphere_wraps_the_year() {
        let rule = parse_posix_tz("NZST-12NZDT,M9.5.0,M4.1.0/3").unwrap_or_else(|| panic!("parse"));
        let january = days_from_civil(2026, 1, 15) * 86_400;
        let june = days_from_civil(2026, 6, 15) * 86_400;
        assert!(posix_offset_at(&rule, january).1);
        assert!(!posix_offset_at(&rule, june).1);
    }

    #[test]
    fn tzif_v1_fixture_parses_and_resolves() {
        // Minimal v1 file: one transition at t=0 to type 1 (+3600 "XST"),
        // type 0 is UTC "UTC".
        let mut bytes: Vec<u8> = Vec::new();
        bytes.extend_from_slice(b"TZif");
        bytes.push(0);
        bytes.extend_from_slice(&[0u8; 15]);
        for count in [0u32, 0, 0, 1, 2, 8] {
            bytes.extend_from_slice(&count.to_be_bytes());
        }
        bytes.extend_from_slice(&0i32.to_be_bytes()); // transition time
        bytes.push(1); // index -> type 1
        bytes.extend_from_slice(&0i32.to_be_bytes()); bytes.push(0); bytes.push(0); // type0 UTC
        bytes.extend_from_slice(&3600i32.to_be_bytes()); bytes.push(0); bytes.push(4); // type1 XST
        bytes.extend_from_slice(b"UTC\0XST\0");
        let info = parse_tzif(&bytes).unwrap_or_else(|| panic!("tzif parse"));
        assert_eq!(tzif_offset_at(&info, -100).0, 0);
        assert_eq!(tzif_offset_at(&info, 100), (3600, false, "XST".to_string()));
    }

    #[test]
    fn age_handles_leap_day_birthdays() {
        // Internal roundtrip in explicit UTC.
        let source = TzSource::Utc;
        let birth = days_from_civil(2020, 2, 29) * 86_400 + 12 * 3600;
        let b = local_from_epoch_in(&source, birth);
        assert_eq!((b.year, b.month, b.day), (2020, 2, 29));
        assert_eq!(epoch_from_local_in(&source, birth), birth);
        // Public age math at midday (timezone-robust): exactly 6 years
        // after 2020-06-15T12:00Z is the 6th anniversary in any zone here.
        let birth_ms = (days_from_civil(2020, 6, 15) * 86_400 + 43_200) as u64 * 1000;
        let now_ms = (days_from_civil(2026, 6, 15) * 86_400 + 43_200) as u64 * 1000;
        let age = time_get_age(birth_ms, now_ms);
        assert_eq!(age.years, 6);
        assert_eq!(age.days_of_year, 0);
        assert!((age.years_fraction - 6.0).abs() < 0.01, "fraction {}", age.years_fraction);

    }

    #[test]
    fn age_handles_anniversary_time_of_day_leap_years_and_dst() {
        let source = TzSource::Posix(parse_posix_tz("EST5EDT,M3.2.0,M11.1.0").unwrap_or_else(|| panic!("parse")));
        let local_ms = |year: i64, month: u32, day: u32, hour: u32| -> u64 {
            let wall = days_from_civil(year, month, i64::from(day)) * 86_400 + i64::from(hour) * 3600;
            (epoch_from_local_in(&source, wall) * 1000) as u64
        };
        let verify = |birth, now, years: u32, days: u32| {
            let age = time_get_age_in(&source, birth, now);
            assert_eq!((age.years, age.days_of_year), (years, days), "fraction {}", age.years_fraction);
            assert!(age.years_fraction >= f64::from(years) && age.years_fraction <= f64::from(years + 1));
        };
        verify(0, local_ms(2025, 1, 15, 12), 0, 0);
        verify(local_ms(2025, 1, 15, 12), local_ms(2025, 1, 15, 11), 0, 0);
        verify(local_ms(2025, 1, 15, 12), local_ms(2026, 1, 15, 11), 0, 364);
        verify(local_ms(2025, 1, 15, 12), local_ms(2026, 1, 15, 12), 1, 0);
        verify(local_ms(2023, 3, 1, 12), local_ms(2024, 3, 1, 13), 1, 0);
        verify(local_ms(2024, 2, 29, 12), local_ms(2025, 2, 28, 13), 0, 365);
        verify(local_ms(2024, 2, 29, 12), local_ms(2025, 3, 1, 13), 1, 0);
        verify(local_ms(2024, 2, 29, 12), local_ms(2028, 2, 29, 13), 4, 0);
        verify(local_ms(2020, 3, 10, 12), local_ms(2021, 3, 10, 11), 0, 365);
        verify(local_ms(2020, 3, 10, 12), local_ms(2021, 3, 10, 12), 1, 0);
        verify(local_ms(2020, 3, 10, 12), local_ms(2021, 3, 19, 12), 1, 8);
    }

}
