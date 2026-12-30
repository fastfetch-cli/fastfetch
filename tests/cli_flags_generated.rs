// Generated from the `--help` output of the fastfetch binary.
//
// Parsed 109 documented long flag(s); skipped 1 unsafe flag(s);
// generated 108 flag test(s) plus one count-consistency test.
//
// Skipped flags (documented but destructive):
//   --gen-config: writes a generated config file to a path on disk
//
// Each flag test runs `<binary> --pipe -s os <FLAG> [VALUE]` and asserts:
//   * the exit status is success
//   * stderr contains none of: `panicked at`, `SIGSEGV`, `SIGILL`
//   * stdout is valid UTF-8
// Safe, non-persistent values are chosen per flag kind; path-like flags use
// a relative name that does not exist, so nothing is read or written.

const PARSED_FLAG_COUNT: usize = 109;
const SKIPPED_FLAG_COUNT: usize = 1;
const GENERATED_FLAG_COUNT: usize = 108;

const SKIPPED_FLAGS: &[(&str, &str)] = &[
    ("--gen-config", "writes a generated config file to a path on disk"),
];

fn fastfetch() -> std::process::Command {
    // NO_CONFIG keeps auto-loaded user config out of these smoke tests.
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_fastfetch"));
    command.env("NO_CONFIG", "1");
    command
}

fn run_flag(args: &[&str]) {
    let output = match fastfetch().args(args).output() {
        Ok(output) => output,
        Err(error) => panic!("failed to spawn fastfetch: {error}"),
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "fastfetch {args:?} exited with {:?}; stderr: {stderr}",
        output.status
    );
    for marker in ["panicked at", "SIGSEGV", "SIGILL"] {
        assert!(
            !stderr.contains(marker),
            "fastfetch {args:?} printed crash marker {marker:?}: {stderr}"
        );
    }
    if let Err(error) = String::from_utf8(output.stdout) {
        panic!("fastfetch {args:?} wrote invalid UTF-8 to stdout: {error}");
    }
}

// Mirrors the generator's help parser so a stale generated file is detected
// when the binary's `--help` output changes.
fn normalize_pseudo(name: &str) -> String {
    let mut out = String::new();
    let mut in_bracket = false;
    for ch in name.chars() {
        if ch == '[' {
            in_bracket = true;
            out.push('1');
        } else if ch == ']' {
            in_bracket = false;
        } else if !in_bracket {
            out.push(ch);
        }
    }
    out
}

fn parse_help_flags(help: &str) -> Vec<String> {
    let mut flags: Vec<String> = Vec::new();
    for line in help.lines() {
        let mut line = line.trim();
        if line.starts_with('-') && !line.starts_with("--") {
            let Some(comma) = line.find(',') else { continue; };
            line = line[comma + 1..].trim();
        }
        if !line.starts_with("--") {
            continue;
        }
        let name: String = line[2..]
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '[' || *ch == ']')
            .collect();
        if name.is_empty() {
            continue;
        }
        let flag = format!("--{}", normalize_pseudo(&name));
        if !flags.contains(&flag) {
            flags.push(flag);
        }
    }
    flags
}

#[test]
fn flag_bar_border_left() {
    run_flag(&["--pipe", "-s", "os", "--bar-border-left", "x"]);
}

#[test]
fn flag_bar_border_left_elapsed() {
    run_flag(&["--pipe", "-s", "os", "--bar-border-left-elapsed", "x"]);
}

#[test]
fn flag_bar_border_right() {
    run_flag(&["--pipe", "-s", "os", "--bar-border-right", "x"]);
}

#[test]
fn flag_bar_border_right_elapsed() {
    run_flag(&["--pipe", "-s", "os", "--bar-border-right-elapsed", "x"]);
}

#[test]
fn flag_bar_char_elapsed() {
    run_flag(&["--pipe", "-s", "os", "--bar-char-elapsed", "x"]);
}

#[test]
fn flag_bar_char_total() {
    run_flag(&["--pipe", "-s", "os", "--bar-char-total", "x"]);
}

#[test]
fn flag_bar_color_border() {
    run_flag(&["--pipe", "-s", "os", "--bar-color-border", "red"]);
}

#[test]
fn flag_bar_color_elapsed() {
    run_flag(&["--pipe", "-s", "os", "--bar-color-elapsed", "red"]);
}

#[test]
fn flag_bar_color_total() {
    run_flag(&["--pipe", "-s", "os", "--bar-color-total", "red"]);
}

#[test]
fn flag_bar_width() {
    run_flag(&["--pipe", "-s", "os", "--bar-width", "2"]);
}

#[test]
fn flag_bright_color() {
    run_flag(&["--pipe", "-s", "os", "--bright-color", "true"]);
}

#[test]
fn flag_chafa() {
    run_flag(&["--pipe", "-s", "os", "--chafa", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_chafa_canvas_mode() {
    run_flag(&["--pipe", "-s", "os", "--chafa-canvas-mode", "TRUECOLOR"]);
}

#[test]
fn flag_chafa_color_space() {
    run_flag(&["--pipe", "-s", "os", "--chafa-color-space", "RGB"]);
}

#[test]
fn flag_chafa_dither_mode() {
    run_flag(&["--pipe", "-s", "os", "--chafa-dither-mode", "NONE"]);
}

#[test]
fn flag_chafa_fg_only() {
    run_flag(&["--pipe", "-s", "os", "--chafa-fg-only", "true"]);
}

#[test]
fn flag_chafa_symbols() {
    run_flag(&["--pipe", "-s", "os", "--chafa-symbols", "x"]);
}

#[test]
fn flag_color() {
    run_flag(&["--pipe", "-s", "os", "--color", "red"]);
}

#[test]
fn flag_color_keys() {
    run_flag(&["--pipe", "-s", "os", "--color-keys", "red"]);
}

#[test]
fn flag_color_output() {
    run_flag(&["--pipe", "-s", "os", "--color-output", "red"]);
}

#[test]
fn flag_color_separator() {
    run_flag(&["--pipe", "-s", "os", "--color-separator", "red"]);
}

#[test]
fn flag_color_title() {
    run_flag(&["--pipe", "-s", "os", "--color-title", "red"]);
}

#[test]
fn flag_config() {
    run_flag(&["--pipe", "-s", "os", "--config", "none"]);
}

#[test]
fn flag_data() {
    run_flag(&["--pipe", "-s", "os", "--data", "hi"]);
}

#[test]
fn flag_data_raw() {
    run_flag(&["--pipe", "-s", "os", "--data-raw", "hi"]);
}

#[test]
fn flag_detect_version() {
    run_flag(&["--pipe", "-s", "os", "--detect-version", "true"]);
}

#[test]
fn flag_disable_linewrap() {
    run_flag(&["--pipe", "-s", "os", "--disable-linewrap", "true"]);
}

#[test]
fn flag_ds_force_drm() {
    run_flag(&["--pipe", "-s", "os", "--ds-force-drm", "false"]);
}

#[test]
fn flag_duration_abbreviation() {
    run_flag(&["--pipe", "-s", "os", "--duration-abbreviation", "true"]);
}

#[test]
fn flag_duration_space_before_unit() {
    run_flag(&["--pipe", "-s", "os", "--duration-space-before-unit", "default"]);
}

#[test]
fn flag_dynamic_interval() {
    run_flag(&["--pipe", "-s", "os", "--dynamic-interval", "0"]);
}

#[test]
fn flag_file() {
    run_flag(&["--pipe", "-s", "os", "--file", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_file_raw() {
    run_flag(&["--pipe", "-s", "os", "--file-raw", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_format() {
    run_flag(&["--pipe", "-s", "os", "--format", "json"]);
}

#[test]
fn flag_fraction_ndigits() {
    run_flag(&["--pipe", "-s", "os", "--fraction-ndigits", "2"]);
}

#[test]
fn flag_fraction_trailing_zeros() {
    run_flag(&["--pipe", "-s", "os", "--fraction-trailing-zeros", "default"]);
}

#[test]
fn flag_freq_ndigits() {
    run_flag(&["--pipe", "-s", "os", "--freq-ndigits", "2"]);
}

#[test]
fn flag_freq_space_before_unit() {
    run_flag(&["--pipe", "-s", "os", "--freq-space-before-unit", "default"]);
}

#[test]
fn flag_help() {
    run_flag(&["--pipe", "-s", "os", "--help"]);
}

#[test]
fn flag_hide_cursor() {
    run_flag(&["--pipe", "-s", "os", "--hide-cursor", "true"]);
}

#[test]
fn flag_iterm() {
    run_flag(&["--pipe", "-s", "os", "--iterm", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_json() {
    run_flag(&["--pipe", "-s", "os", "--json", "true"]);
}

#[test]
fn flag_key_language() {
    run_flag(&["--pipe", "-s", "os", "--key-language", "en"]);
}

#[test]
fn flag_key_padding_left() {
    run_flag(&["--pipe", "-s", "os", "--key-padding-left", "2"]);
}

#[test]
fn flag_key_type() {
    run_flag(&["--pipe", "-s", "os", "--key-type", "string"]);
}

#[test]
fn flag_key_width() {
    run_flag(&["--pipe", "-s", "os", "--key-width", "2"]);
}

#[test]
fn flag_kitty() {
    run_flag(&["--pipe", "-s", "os", "--kitty", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_kitty_direct() {
    run_flag(&["--pipe", "-s", "os", "--kitty-direct", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_kitty_icat() {
    run_flag(&["--pipe", "-s", "os", "--kitty-icat", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_kitty_stream() {
    run_flag(&["--pipe", "-s", "os", "--kitty-stream", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_list_config_paths() {
    run_flag(&["--pipe", "-s", "os", "--list-config-paths"]);
}

#[test]
fn flag_list_data_paths() {
    run_flag(&["--pipe", "-s", "os", "--list-data-paths"]);
}

#[test]
fn flag_list_features() {
    run_flag(&["--pipe", "-s", "os", "--list-features"]);
}

#[test]
fn flag_list_logos() {
    run_flag(&["--pipe", "-s", "os", "--list-logos"]);
}

#[test]
fn flag_list_modules() {
    run_flag(&["--pipe", "-s", "os", "--list-modules"]);
}

#[test]
fn flag_list_presets() {
    run_flag(&["--pipe", "-s", "os", "--list-presets"]);
}

#[test]
fn flag_logo() {
    run_flag(&["--pipe", "-s", "os", "--logo", "none"]);
}

#[test]
fn flag_logo_animation_frame() {
    run_flag(&["--pipe", "-s", "os", "--logo-animation-frame", "2"]);
}

#[test]
fn flag_logo_cache() {
    run_flag(&["--pipe", "-s", "os", "--logo-cache", "true"]);
}

#[test]
fn flag_logo_color_1() {
    run_flag(&["--pipe", "-s", "os", "--logo-color-1", "red"]);
}

#[test]
fn flag_logo_height() {
    run_flag(&["--pipe", "-s", "os", "--logo-height", "2"]);
}

#[test]
fn flag_logo_padding() {
    run_flag(&["--pipe", "-s", "os", "--logo-padding", "2"]);
}

#[test]
fn flag_logo_padding_bottom() {
    run_flag(&["--pipe", "-s", "os", "--logo-padding-bottom", "2"]);
}

#[test]
fn flag_logo_padding_left() {
    run_flag(&["--pipe", "-s", "os", "--logo-padding-left", "2"]);
}

#[test]
fn flag_logo_padding_right() {
    run_flag(&["--pipe", "-s", "os", "--logo-padding-right", "2"]);
}

#[test]
fn flag_logo_padding_top() {
    run_flag(&["--pipe", "-s", "os", "--logo-padding-top", "2"]);
}

#[test]
fn flag_logo_position() {
    run_flag(&["--pipe", "-s", "os", "--logo-position", "auto"]);
}

#[test]
fn flag_logo_preserve_aspect_ratio() {
    run_flag(&["--pipe", "-s", "os", "--logo-preserve-aspect-ratio", "true"]);
}

#[test]
fn flag_logo_print_remaining() {
    run_flag(&["--pipe", "-s", "os", "--logo-print-remaining", "true"]);
}

#[test]
fn flag_logo_spin_angle() {
    run_flag(&["--pipe", "-s", "os", "--logo-spin-angle", "2"]);
}

#[test]
fn flag_logo_spin_speed_per_frame() {
    run_flag(&["--pipe", "-s", "os", "--logo-spin-speed-per-frame", "2"]);
}

#[test]
fn flag_logo_spin_speed_per_round() {
    run_flag(&["--pipe", "-s", "os", "--logo-spin-speed-per-round", "2"]);
}

#[test]
fn flag_logo_spin_tilt() {
    run_flag(&["--pipe", "-s", "os", "--logo-spin-tilt", "2"]);
}

#[test]
fn flag_logo_type() {
    run_flag(&["--pipe", "-s", "os", "--logo-type", "auto"]);
}

#[test]
fn flag_logo_width() {
    run_flag(&["--pipe", "-s", "os", "--logo-width", "2"]);
}

#[test]
fn flag_no_buffer() {
    run_flag(&["--pipe", "-s", "os", "--no-buffer", "true"]);
}

#[test]
fn flag_percent_color_green() {
    run_flag(&["--pipe", "-s", "os", "--percent-color-green", "red"]);
}

#[test]
fn flag_percent_color_red() {
    run_flag(&["--pipe", "-s", "os", "--percent-color-red", "red"]);
}

#[test]
fn flag_percent_color_yellow() {
    run_flag(&["--pipe", "-s", "os", "--percent-color-yellow", "red"]);
}

#[test]
fn flag_percent_ndigits() {
    run_flag(&["--pipe", "-s", "os", "--percent-ndigits", "2"]);
}

#[test]
fn flag_percent_space_before_unit() {
    run_flag(&["--pipe", "-s", "os", "--percent-space-before-unit", "default"]);
}

#[test]
fn flag_percent_type() {
    run_flag(&["--pipe", "-s", "os", "--percent-type", "2"]);
}

#[test]
fn flag_percent_width() {
    run_flag(&["--pipe", "-s", "os", "--percent-width", "2"]);
}

#[test]
fn flag_pipe() {
    run_flag(&["--pipe", "-s", "os", "--pipe", "true"]);
}

#[test]
fn flag_print_logos() {
    run_flag(&["--pipe", "-s", "os", "--print-logos"]);
}

#[test]
fn flag_print_structure() {
    run_flag(&["--pipe", "-s", "os", "--print-structure"]);
}

#[test]
fn flag_processing_timeout() {
    run_flag(&["--pipe", "-s", "os", "--processing-timeout", "2"]);
}

#[test]
fn flag_raw() {
    run_flag(&["--pipe", "-s", "os", "--raw", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_separator() {
    run_flag(&["--pipe", "-s", "os", "--separator", "x"]);
}

#[test]
fn flag_show_errors() {
    run_flag(&["--pipe", "-s", "os", "--show-errors", "true"]);
}

#[test]
fn flag_sixel() {
    run_flag(&["--pipe", "-s", "os", "--sixel", "__fastfetch_generated_no_such_file__"]);
}

#[test]
fn flag_size_binary_prefix() {
    run_flag(&["--pipe", "-s", "os", "--size-binary-prefix", "IEC"]);
}

#[test]
fn flag_size_max_prefix() {
    run_flag(&["--pipe", "-s", "os", "--size-max-prefix", "GB"]);
}

#[test]
fn flag_size_ndigits() {
    run_flag(&["--pipe", "-s", "os", "--size-ndigits", "2"]);
}

#[test]
fn flag_size_space_before_unit() {
    run_flag(&["--pipe", "-s", "os", "--size-space-before-unit", "default"]);
}

#[test]
fn flag_stat() {
    run_flag(&["--pipe", "-s", "os", "--stat", "true"]);
}

#[test]
fn flag_structure() {
    run_flag(&["--pipe", "-s", "os", "--structure", "os"]);
}

#[test]
fn flag_structure_disabled() {
    run_flag(&["--pipe", "-s", "os", "--structure-disabled", "os"]);
}

#[test]
fn flag_temp_color_green() {
    run_flag(&["--pipe", "-s", "os", "--temp-color-green", "red"]);
}

#[test]
fn flag_temp_color_red() {
    run_flag(&["--pipe", "-s", "os", "--temp-color-red", "red"]);
}

#[test]
fn flag_temp_color_yellow() {
    run_flag(&["--pipe", "-s", "os", "--temp-color-yellow", "red"]);
}

#[test]
fn flag_temp_ndigits() {
    run_flag(&["--pipe", "-s", "os", "--temp-ndigits", "2"]);
}

#[test]
fn flag_temp_space_before_unit() {
    run_flag(&["--pipe", "-s", "os", "--temp-space-before-unit", "default"]);
}

#[test]
fn flag_temp_unit() {
    run_flag(&["--pipe", "-s", "os", "--temp-unit", "C"]);
}

#[test]
fn flag_thread() {
    run_flag(&["--pipe", "-s", "os", "--thread", "true"]);
}

#[test]
fn flag_version() {
    run_flag(&["--pipe", "-s", "os", "--version"]);
}

#[test]
fn flag_version_raw() {
    run_flag(&["--pipe", "-s", "os", "--version-raw"]);
}

#[test]
fn flag_watch() {
    run_flag(&["--pipe", "-s", "os", "--watch", "0"]);
}

#[test]
fn generated_count_matches_parsed_flag_count() {
    let output = match fastfetch().arg("--help").output() {
        Ok(output) => output,
        Err(error) => panic!("failed to spawn fastfetch --help: {error}"),
    };
    assert!(output.status.success(), "fastfetch --help failed");
    let help = match String::from_utf8(output.stdout) {
        Ok(help) => help,
        Err(error) => panic!("fastfetch --help wrote invalid UTF-8: {error}"),
    };
    let parsed = parse_help_flags(&help);
    assert_eq!(
        parsed.len(),
        PARSED_FLAG_COUNT,
        "--help changed ({} flags, expected {})",
        parsed.len(),
        PARSED_FLAG_COUNT
    );
    let generated: Vec<&str> = parsed
        .iter()
        .map(String::as_str)
        .filter(|flag| !SKIPPED_FLAGS.iter().any(|(skipped, _)| skipped == flag))
        .collect();
    assert_eq!(generated.len(), GENERATED_FLAG_COUNT);
    assert_eq!(PARSED_FLAG_COUNT, GENERATED_FLAG_COUNT + SKIPPED_FLAG_COUNT);
}
