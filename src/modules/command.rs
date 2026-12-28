//! `command` module: output of a config-supplied shell command, ported
//! from command.c and detection/command/command.c. Defaults: /bin/sh -c,
//! stdout and stderr merged, one keyless "Command" row (or "Command N"
//! per line with splitLines). Only exit 127 is an error, matching
//! ffProcessReadOutput's comment; other exit codes still print output.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
};

/// ffDetectCommand: the merged output, or the exact upstream error string.
/// `timeout_ms` is `general.processingTimeout` (negative = block forever).
fn run_result(timeout_ms: i32, text: &str, shell: &str, param: Option<&str>) -> Result<String, &'static str> {
    if text.is_empty() {
        return Err("No command text specified");
    }
    let argv: Vec<&str> = match param.filter(|param| !param.is_empty()) {
        Some(param) => vec![shell, param, text],
        None => vec![shell, text],
    };
    crate::process::append_both(&argv, timeout_ms)
}

/// Runs one config command; errors are rows hidden by default.
pub fn run_text(
    text: &str,
    shell: &str,
    param: Option<&str>,
    split_lines: bool,
    instance: &Instance,
) -> Vec<Row> {
    let Ok(result) = run_result(instance.processing_timeout, text, shell, param) else {
        return Vec::new();
    };
    if result.is_empty() {
        // "No result generated" is an error row, hidden by default.
        return Vec::new();
    }

    let format = crate::modules::entry_format(instance.entry);
    let render = |line: &str| -> String {
        if let Some(format) = format {
            let args = [crate::format_args::FormatArg {
                name: "result",
                value: crate::format_args::ArgValue::Str(line),
            }];
            crate::format_args::parse_format_string(
                format,
                &args,
                args.len() as u32,
                &crate::format_args::EngineEnv::new(instance),
            )
        } else {
            line.to_string()
        }
    };
    if !split_lines {
        return vec![Row::new(instance.display_name("command"), render(&result))];
    }
    result
        .lines()
        .enumerate()
        .map(|(index, line)| {
            // splitLines numbers from 1, so even a single line is "Command 1".
            Row::new(
                &format!("{} {}", instance.display_name("command"), index + 1),
                render(line),
            )
            .with_index(index as u32 + 1)
        })
        .collect()
}

/// ffGenerateCommandJsonResult: the whole output as one string, or one
/// array entry per line with splitLines.
pub fn json(
    text: &str,
    shell: &str,
    param: Option<&str>,
    split_lines: bool,
    instance: &Instance,
) -> JsonOutcome {
    let result = match run_result(instance.processing_timeout, text, shell, param) {
        Ok(result) => result,
        Err(error) => return JsonOutcome::Error(error.to_string()),
    };
    if result.is_empty() {
        return JsonOutcome::Error("No result generated".to_string());
    }
    if split_lines {
        JsonOutcome::Result(Json::Array(
            result.lines().map(|line| Json::Str(line.to_string())).collect(),
        ))
    } else {
        JsonOutcome::Result(Json::Str(result))
    }
}

pub fn run(_instance: &Instance) -> Vec<Row> {
    // No command text configured; the error row is hidden by default.
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance() -> crate::instance::Instance {
        crate::instance::Instance::new(
            &crate::cli::Cli {
                key_language: None,
                duration_abbreviation: None,
                duration_space_before_unit: None,
                size_binary_prefix: None,
                size_ndigits: None,
                size_max_prefix: None,
                size_space_before_unit: None,
                freq_ndigits: None,
                freq_space_before_unit: None,
                temp_unit: None,
                temp_ndigits: None,
                temp_color_green: None,
                temp_color_yellow: None,
                temp_color_red: None,
                temp_space_before_unit: None,
                percent_type: None,
                percent_ndigits: None,
                percent_color_green: None,
                percent_color_yellow: None,
                percent_color_red: None,
                percent_space_before_unit: None,
                percent_width: None,
                fraction_ndigits: None,
                fraction_trailing_zeros: None,
                bar_char_elapsed: None,
                bar_char_total: None,
                bar_border_left: None,
                bar_border_right: None,
                bar_border_left_elapsed: None,
                bar_border_right_elapsed: None,
                bar_color_elapsed: None,
                bar_color_total: None,
                bar_color_border: None,
                bar_width: None,
                logo_position: None,
                structure: None,
                logo_none: false,
                logo_small: false,
                logo_source: None,
                logo_width: None,
                logo_height: None,
                logo_padding_top: None,
                logo_padding_bottom: None,
                logo_padding_left: None,
                logo_padding_right: None,
                logo_print_remaining: None,
                logo_type: None,
                logo_animation_frame: None,
                logo_colors: Vec::new(),
                logo_spin_speed_per_frame: None,
                logo_spin_speed_per_round: None,
                logo_spin_tilt: None,
                logo_spin_angle: None,
                logo_preserve_aspect_ratio: None,
                show_errors: None,
                stat: None,
                processing_timeout: None,
                player_name: None,
                disable_linewrap: None,
                hide_cursor: None,
                key_value_separator: None,
                color_keys: None,
                color_title: None,
                color_output: None,
                color_separator: None,
                key_width: None,
                key_padding_left: None,
                key_type: None,
                bright_color: None,
                pipe: None,
                watch_interval: 0,
                format_json: false,
                config: None,
                config_loaded: false,
            },
            false,
            false,
            -1,
            5000,
            String::new(),
            false,
            false,
            crate::instance::DisplaySurface::default(),
            Default::default(),
            crate::logo::LogoOptions::default(),
            &[],
        )
    }

    fn available_shell() -> &'static str {
        ["/bin/sh", "/system/bin/sh"]
            .into_iter()
            .find(|path| std::path::Path::new(path).exists())
            .unwrap_or("/bin/sh")
    }

    #[test]
    fn runs_and_splits_lines() {
        let shell = available_shell();
        let instance = instance();
        let rows = run_text("echo one; echo two", shell, Some("-c"), true, &instance);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].key.as_deref(), Some("Command 1"));
        assert_eq!(rows[0].value, "one");
        assert_eq!(rows[1].key.as_deref(), Some("Command 2"));

        let rows = run_text("echo single", shell, Some("-c"), false, &instance);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key.as_deref(), Some("Command"));
        assert_eq!(rows[0].value, "single");
    }

    #[test]
    fn hides_empty_and_missing() {
        let shell = available_shell();
        let instance = instance();
        assert!(run_text("", shell, Some("-c"), false, &instance).is_empty());
        assert!(run_text("exit 0", shell, Some("-c"), false, &instance).is_empty());
        assert!(run_text("echo hi", "/nonexistent-shell", None, false, &instance).is_empty());
    }
}
