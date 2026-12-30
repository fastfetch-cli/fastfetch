//! `locale` module: system locale from the environment.

use crate::{
    instance::Instance,
    json::JsonOutcome,
    modules::Row,
};

pub fn run(instance: &Instance) -> Vec<Row> {
    let locale = std::env::var("LC_ALL")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_else(|_| "unknown".to_string());

    let Some(format) = crate::modules::entry_format(instance.entry) else {
        return vec![Row::new(instance.display_name("locale"), locale)];
    };

    // Upstream FF_PRINT_FORMAT_CHECKED passes the single detected locale
    // strbuf as an FF_ARG_TYPE_STRBUF (`result`). Wire against the value
    // this function actually prints so the default and custom paths agree.
    let args = [
        crate::format_args::FormatArg { name: "result", value: crate::format_args::ArgValue::Str(&locale) },
    ];
    let rendered = crate::format_args::parse_format_string(format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
    vec![Row::new(instance.display_name("locale"), rendered)]
}

/// ffDetectLocale: LC_ALL, then LANG, then the current LC_TIME locale.
fn detect() -> Result<String, &'static str> {
    for key in ["LC_ALL", "LANG"] {
        if let Ok(value) = std::env::var(key)
            && !value.is_empty()
        {
            return Ok(value);
        }
    }
    if let Ok(value) = std::env::var("LC_TIME")
        && !value.is_empty()
    {
        return Ok(value);
    }
    // System-wide defaults (systemd locale.conf, Debian /etc/default/locale)
    // replace the setlocale(LC_TIME, nullptr) query; glibc itself never
    // reads these files, PAM/systemd do, which is where the value in a
    // normal login session comes from.
    for path in ["/etc/locale.conf", "/etc/default/locale"] {
        if let Some(content) = crate::util::read_file(path) {
            for key in ["LC_TIME", "LANG", "LC_ALL"] {
                if let Some((_, value)) = crate::util::parse_kv(&content)
                    .into_iter()
                    .find(|(k, _)| *k == key)
                    && !value.is_empty()
                {
                    return Ok(value.to_string());
                }
            }
        }
    }
    Err("Failed to detect locale")
}

/// ffGenerateLocaleJsonResult.
pub fn json(_instance: &Instance) -> JsonOutcome {
    match detect() {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(locale) => JsonOutcome::Result(locale.into()),
    }
}
