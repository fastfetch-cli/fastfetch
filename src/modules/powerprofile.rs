//! `powerprofile` module: active OS power profile, ported from
//! detection/powerprofile/powerprofile_linux.c and
//! modules/powerprofile/powerprofile.c.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

pub struct PowerProfileResult {
    pub profile: String,
    pub platform_api: &'static str,
}

fn platform_profile_to_display(value: &str) -> Option<&'static str> {
    Some(match value {
        "low-power" => "Power Saver",
        "quiet" => "Quiet",
        "cool" => "Cool",
        "balanced" => "Balanced",
        "balanced-performance" => "Balanced Performance",
        "performance" => "Performance",
        _ => return None,
    })
}

fn epp_to_display(value: &str) -> Option<&'static str> {
    Some(match value {
        "power" => "Power Saver",
        "balance_power" => "Balanced Power",
        "default" => "Balanced",
        "balance_performance" => "Balanced Performance",
        "performance" => "Performance",
        _ => return None,
    })
}

fn ppd_to_display(value: &str) -> Option<&'static str> {
    Some(match value {
        "power-saver" => "Power Saver",
        "balanced" => "Balanced",
        "performance" => "Performance",
        _ => return None,
    })
}

fn tuned_to_display(value: &str) -> Option<&'static str> {
    Some(match value {
        "powersave" => "Power Saver",
        "balanced" | "balanced-battery" => "Balanced",
        "throughput-performance" => "Performance",
        _ => return None,
    })
}

fn detect() -> Result<PowerProfileResult, &'static str> {
    if let Some(value) = util::read_trimmed("/sys/firmware/acpi/platform_profile") {
        let value = value.trim();
        if !value.is_empty() {
            let profile = platform_profile_to_display(value).unwrap_or(value).to_string();
            return Ok(PowerProfileResult { profile, platform_api: "ACPI platform_profile" });
        }
    }

    if let Some(value) =
        util::read_trimmed("/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference")
    {
        let value = value.trim();
        if !value.is_empty() {
            let profile = epp_to_display(value).unwrap_or(value).to_string();
            return Ok(PowerProfileResult {
                profile,
                platform_api: "cpufreq energy_performance_preference",
            });
        }
    }

    if let Some(value) = util::read_trimmed("/etc/tuned/active_profile") {
        let value = value.trim();
        if !value.is_empty() {
            let profile = tuned_to_display(value).unwrap_or(value).to_string();
            return Ok(PowerProfileResult { profile, platform_api: "tuned active_profile" });
        }
    }

    if let Some(content) = util::read_file("/var/lib/power-profiles-daemon/state.ini") {
        let after = content
            .split_once("\nProfile=")
            .map(|(_, rest)| rest)
            .or_else(|| content.strip_prefix("Profile="));
        if let Some(rest) = after {
            let value = rest.split('\n').next().unwrap_or("").trim();
            if !value.is_empty() {
                let profile = ppd_to_display(value).unwrap_or(value).to_string();
                return Ok(PowerProfileResult {
                    profile,
                    platform_api: "power-profiles-daemon state",
                });
            }
        }
    }

    Err("No ACPI platform profile, cpufreq energy performance preference, TuneD profile or power-profiles-daemon state found")
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let result = match detect() {
        Ok(result) => result,
        Err(error) => return vec![Row::error(instance.display_name("powerprofile"), error)],
    };
    let Some(format) = crate::modules::entry_format(instance.entry) else {
        return vec![Row::new(instance.display_name("powerprofile"), result.profile)];
    };
    let args = [
        crate::format_args::FormatArg { name: "profile", value: crate::format_args::ArgValue::Str(&result.profile) },
        crate::format_args::FormatArg { name: "platform-api", value: crate::format_args::ArgValue::Str(result.platform_api) },
    ];
    let rendered = crate::format_args::parse_format_string(
        format,
        &args,
        args.len() as u32,
        &crate::format_args::EngineEnv::new(instance),
    );
    vec![Row::new(instance.display_name("powerprofile"), rendered)]
}

pub fn json(_instance: &Instance) -> JsonOutcome {
    match detect() {
        Ok(result) => {
            let mut obj = Json::obj();
            obj.push("profile", result.profile);
            obj.push("platformApi", result.platform_api);
            JsonOutcome::Result(obj)
        },
        Err(error) => JsonOutcome::Error(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_profile_names_like_upstream() {
        assert_eq!(platform_profile_to_display("low-power"), Some("Power Saver"));
        assert_eq!(platform_profile_to_display("balanced-performance"), Some("Balanced Performance"));
        assert_eq!(platform_profile_to_display("vendor-turbo"), None);
        assert_eq!(epp_to_display("balance_power"), Some("Balanced Power"));
        assert_eq!(epp_to_display("default"), Some("Balanced"));
        assert_eq!(ppd_to_display("power-saver"), Some("Power Saver"));
        assert_eq!(tuned_to_display("balanced-battery"), Some("Balanced"));
        assert_eq!(tuned_to_display("throughput-performance"), Some("Performance"));
    }
}
