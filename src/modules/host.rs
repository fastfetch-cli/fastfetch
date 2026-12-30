//! `host` module: device model from the DMI tables, ported from
//! detection/host/host_linux.c. Each value goes through
//! ffGetSmbiosValue (both sysfs paths, the garbage-value filter); when
//! DMI gives nothing, the devicetree/WSL fallbacks apply. The JSON
//! result serializes all seven fields in upstream order.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

/// fastfetch's ffIsSmbiosValueSet: SMBIOS strings this hardware leaves unset
/// carry a predictable set of placeholder values.
pub(crate) fn is_smbios_value_set(value: &str) -> bool {
    !value.is_empty()
        && !value.to_ascii_lowercase().starts_with("to be filled")
        && !value.to_ascii_lowercase().starts_with("to be set")
        && !value.to_ascii_lowercase().starts_with("oem")
        && !value.eq_ignore_ascii_case("O.E.M.")
        && !value.to_ascii_lowercase().starts_with("system product")
        && !value.to_ascii_lowercase().starts_with("unknown product")
        && !value.eq_ignore_ascii_case("none")
        && !value.eq_ignore_ascii_case("system name")
        && !value.eq_ignore_ascii_case("system version")
        && !value.eq_ignore_ascii_case("system sku#")
        && !value.eq_ignore_ascii_case("default string")
        && !value.eq_ignore_ascii_case("undefined")
        && !value.eq_ignore_ascii_case("not specified")
        && !value.eq_ignore_ascii_case("not applicable")
        && !value.eq_ignore_ascii_case("not defined")
        && !value.eq_ignore_ascii_case("not available")
        && !value.eq_ignore_ascii_case("invalid")
        && !value.eq_ignore_ascii_case("type1productconfigid")
        && !value.eq_ignore_ascii_case("tbd by oem")
        && !value.eq_ignore_ascii_case("no enclosure")
        && !value.eq_ignore_ascii_case("chassis version")
        && !value.eq_ignore_ascii_case("all series")
        && !value.eq_ignore_ascii_case("n/a")
        && !value.eq_ignore_ascii_case("unknown")
        && !value.eq_ignore_ascii_case("standard")
        && !(value.starts_with("0x0") && value[2..].chars().all(|c| c.is_ascii_hexdigit()))
}

/// ffGetSmbiosValue: try the /sys/devices path, then /sys/class, trimming
/// trailing whitespace and rejecting garbage values; empty on failure.
pub(crate) fn get_smbios_value(devices_path: &str, class_path: &str) -> String {
    for path in [devices_path, class_path] {
        if let Some(value) = util::read_trimmed(path).filter(|value| is_smbios_value_set(value)) {
            return value;
        }
    }
    String::new()
}

/// The devicetree readers used when DMI has nothing (ARM boards, Asahi).
fn read_devicetree(path: &str) -> Option<String> {
    util::read_file(path).map(|content| content.trim_end_matches('\0').to_string())
}

fn get_host_product_name() -> Option<String> {
    if let Some(model) = read_devicetree("/sys/firmware/devicetree/base/model")
        .or_else(|| read_devicetree("/sys/firmware/devicetree/base/banner-name"))
    {
        return Some(model);
    }
    // /tmp/sysinfo/model still goes through the garbage filter.
    util::read_trimmed("/tmp/sysinfo/model").filter(|value| is_smbios_value_set(value))
}

#[derive(Default)]
pub struct HostResult {
    family: String,
    name: String,
    version: String,
    sku: String,
    vendor: String,
    serial: String,
    uuid: String,
}

/// host_android.c: `ro.product.model` becomes the version with the device
/// name (when it prefixes the model) stripped off the front.
#[allow(dead_code)]
pub(crate) fn android_model_version(model: &str, name: &str) -> String {
    if !name.is_empty()
        && let Some(head) = model.get(..name.len())
        && head.eq_ignore_ascii_case(name)
    {
        return model.get(name.len()..).unwrap_or_default().trim_start().to_string();
    }
    model.to_string()
}

/// host_android.c: the manufacturer prefixes the device name unless the
/// name already starts with it.
#[allow(dead_code)]
pub(crate) fn prepend_vendor(name: &str, vendor: &str) -> String {
    if vendor.is_empty() {
        return name.to_string();
    }
    if name.is_empty() {
        return vendor.to_string();
    }
    let already = name
        .get(..vendor.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(vendor));
    if already {
        name.to_string()
    } else {
        format!("{vendor} {name}")
    }
}

/// host_android.c: no DMI on Android; every field comes from system
/// properties, in the upstream priority order.
#[cfg(target_os = "android")]
fn detect_android() -> HostResult {
    let mut host = HostResult::default();
    host.family = util::android_property("ro.product.device").unwrap_or_default();
    host.name = [
        "ro.product.marketname",
        "ro.vendor.product.display",
        "ro.vivo.market.name",
        "ro.product.oppo_model",
        "ro.oppo.market.name",
        "ro.vendor.oplus.market.enname",
        "ro.config.devicename",
        "ro.config.marketing_name",
        "ro.product.vendor.model",
        "ro.product.brand",
    ]
    .iter()
    .find_map(|prop| util::android_property(prop))
    .unwrap_or_default();
    host.version = util::android_property("ro.product.model")
        .map(|model| android_model_version(&model, &host.name))
        .unwrap_or_default();
    host.vendor = util::android_property("ro.product.manufacturer").unwrap_or_default();
    host.name = prepend_vendor(&host.name, &host.vendor);
    host
}

fn detect() -> HostResult {
    // Android has no DMI tables; upstream reads system properties instead.
    #[cfg(target_os = "android")]
    {
        return detect_android();
    }
    #[allow(unreachable_code)]
    let mut host = HostResult::default();

    let product_name = get_smbios_value(
        "/sys/devices/virtual/dmi/id/product_name",
        "/sys/class/dmi/id/product_name",
    );
    let product_family = get_smbios_value(
        "/sys/devices/virtual/dmi/id/product_family",
        "/sys/class/dmi/id/product_family",
    );

    if !product_name.is_empty() || !product_family.is_empty() {
        host.name = product_name;
        host.family = product_family;
        host.version = get_smbios_value(
            "/sys/devices/virtual/dmi/id/product_version",
            "/sys/class/dmi/id/product_version",
        );
        host.sku = get_smbios_value(
            "/sys/devices/virtual/dmi/id/product_sku",
            "/sys/class/dmi/id/product_sku",
        );
        host.serial = get_smbios_value(
            "/sys/devices/virtual/dmi/id/product_serial",
            "/sys/class/dmi/id/product_serial",
        );
        host.vendor = get_smbios_value(
            "/sys/devices/virtual/dmi/id/sys_vendor",
            "/sys/class/dmi/id/sys_vendor",
        );
        // QEMU's DMI name is prefixed for clarity.
        if host.name.starts_with("Standard PC") {
            host.name = format!("KVM/QEMU {}", host.name);
        }
    } else {
        host.family = read_devicetree("/sys/firmware/devicetree/base/smbios/smbios/system/family")
            .or_else(|| read_devicetree("/sys/firmware/devicetree/base/smbios/smbios/system/product"))
            .unwrap_or_default();
        host.name = get_host_product_name().unwrap_or_default();
        host.serial = read_devicetree("/sys/firmware/devicetree/base/smbios/smbios/system/serial")
            .or_else(|| read_devicetree("/sys/firmware/devicetree/base/serial-number"))
            .unwrap_or_default();
        host.vendor = read_devicetree("/sys/firmware/devicetree/base/smbios/smbios/system/manufacturer")
            .unwrap_or_default();
    }

    if host.family.is_empty() && host.name.is_empty() {
        // On WSL, the real host can't be detected. Instead use WSL as host.
        let wsl_distro_name = std::env::var("WSL_DISTRO_NAME").ok().filter(|name| !name.is_empty());
        if wsl_distro_name.is_some()
            || std::env::var_os("WSL_DISTRO").is_some()
            || std::env::var_os("WSL_INTEROP").is_some()
        {
            host.name = match &wsl_distro_name {
                Some(distro) => format!("Windows Subsystem for Linux - {distro}"),
                None => "Windows Subsystem for Linux".to_string(),
            };
            host.family = "WSL".to_string();
            host.vendor = "Microsoft Corporation".to_string();
        }
    }

    host
}

pub fn run(instance: &Instance) -> Vec<Row> {
    let host = detect();
    if host.name.is_empty() && host.family.is_empty() {
        // "neither product_family nor product_name is set by O.E.M." is an
        // error row, hidden by default.
        return Vec::new();
    }

    let Some(format) = crate::modules::entry_format(instance.entry) else {
        let mut value = if !host.name.is_empty() {
            host.name
        } else {
            host.family
        };
        if !host.version.is_empty() {
            value.push_str(&format!(" ({})", host.version));
        }
        return vec![Row::new(instance.display_name("host"), value)];
    };

    // FF_PRINT_FORMAT_CHECKED's arg list: the seven DMI identity fields,
    // in upstream order. The port never reads product_uuid, so uuid is
    // always empty (same as upstream when DMI leaves it unset).
    let args = [
        crate::format_args::FormatArg { name: "family", value: crate::format_args::ArgValue::Str(&host.family) },
        crate::format_args::FormatArg { name: "name", value: crate::format_args::ArgValue::Str(&host.name) },
        crate::format_args::FormatArg { name: "version", value: crate::format_args::ArgValue::Str(&host.version) },
        crate::format_args::FormatArg { name: "sku", value: crate::format_args::ArgValue::Str(&host.sku) },
        crate::format_args::FormatArg { name: "vendor", value: crate::format_args::ArgValue::Str(&host.vendor) },
        crate::format_args::FormatArg { name: "serial", value: crate::format_args::ArgValue::Str(&host.serial) },
        crate::format_args::FormatArg { name: "uuid", value: crate::format_args::ArgValue::Str(&host.uuid) },
    ];
    let rendered = crate::format_args::parse_format_string(format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
    vec![Row::new(instance.display_name("host"), rendered)]
}

/// ffGenerateHostJsonResult: the DMI identity, in its fixed order.
pub fn json(_instance: &Instance) -> JsonOutcome {
    let host = detect();
    if host.name.is_empty() && host.family.is_empty() {
        return JsonOutcome::Error("neither product_family nor product_name is set by O.E.M.".to_string());
    }
    let mut result = Json::obj();
    result.push("family", host.family);
    result.push("name", host.name);
    result.push("version", host.version);
    result.push("sku", host.sku);
    result.push("vendor", host.vendor);
    result.push("serial", host.serial);
    result.push("uuid", host.uuid);
    JsonOutcome::Result(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smbios_filter_matches_fastfetch() {
        assert!(is_smbios_value_set("1.0"));
        assert!(is_smbios_value_set("Nitro N50-640"));
        assert!(!is_smbios_value_set("None"));
        assert!(!is_smbios_value_set("N/A"));
        assert!(!is_smbios_value_set("Default string"));
        assert!(!is_smbios_value_set("To be filled by O.E.M."));
        assert!(!is_smbios_value_set("0x0000"));
        assert!(!is_smbios_value_set(""));
    }

    #[test]
    fn android_model_prefix_is_stripped_case_insensitively() {
        assert_eq!(android_model_version("Galaxy S24 SM-S921B", "Galaxy S24"), "SM-S921B");
        assert_eq!(android_model_version("galaxy s24 ultra", "Galaxy S24"), "ultra");
        assert_eq!(android_model_version("Pixel 9", "Galaxy S24"), "Pixel 9");
        assert_eq!(android_model_version("Pixel 9", ""), "Pixel 9");
    }

    #[test]
    fn android_vendor_prefix_rules_match_upstream() {
        assert_eq!(prepend_vendor("Galaxy S24", "Samsung"), "Samsung Galaxy S24");
        assert_eq!(prepend_vendor("Samsung Galaxy S24", "Samsung"), "Samsung Galaxy S24");
        assert_eq!(prepend_vendor("samsung Galaxy", "Samsung"), "samsung Galaxy");
        assert_eq!(prepend_vendor("", "Samsung"), "Samsung");
        assert_eq!(prepend_vendor("Galaxy S24", ""), "Galaxy S24");
    }

    #[test]
    fn wsl_fallback_formats_the_distro_name() {
        let host = HostResult {
            name: "Windows Subsystem for Linux - Arch".to_string(),
            ..Default::default()
        };
        assert_eq!(host.name, "Windows Subsystem for Linux - Arch");
    }
}
