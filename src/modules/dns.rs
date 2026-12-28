//! `dns` module: nameservers from resolv.conf, ported from dns_linux.c. The
//! system file first; a lone 127.0.0.53 or 127.0.0.1 entry is replaced by the
//! systemd-resolved / NetworkManager files, and empty results fall back to
//! the resolvconf, dnsmasq and openresolv locations. IPv4 addresses print
//! before IPv6 ones.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    util,
};

const DNS_IPV4: u8 = 1;
const DNS_IPV6: u8 = 2;
const DNS_BOTH: u8 = DNS_IPV4 | DNS_IPV6;

#[derive(Clone)]
struct DnsOptions {
    show_type: u8,
    errors: Vec<String>,
}

impl DnsOptions {
    fn from_instance(instance: &Instance) -> Self {
        let mut options = Self { show_type: DNS_BOTH, errors: Vec::new() };
        let Some(value) = instance.entry.and_then(|entry| entry.get("showType")) else {
            return options;
        };
        let parsed = match value {
            crate::jsonc::Value::Str(name) => match name.to_ascii_lowercase().as_str() {
                "both" => Ok(DNS_BOTH),
                "ipv4" => Ok(DNS_IPV4),
                "ipv6" => Ok(DNS_IPV6),
                _ => Err("Invalid enum string"),
            },
            crate::jsonc::Value::UInt(code) => match *code {
                1..=3 => Ok(*code as u8),
                _ => Err("Invalid enum integer"),
            },
            crate::jsonc::Value::Int(code) => match *code {
                1..=3 => Ok(*code as u8),
                _ => Err("Invalid enum integer"),
            },
            _ => Err("Invalid enum value type; must be a string or integer"),
        };
        match parsed {
            Ok(show_type) => options.show_type = show_type,
            Err(error) => options.errors.push(format!("Invalid showType value: {error}")),
        }
        options
    }
}

fn parse_resolv_content_filtered(content: &str, show_type: u8) -> Vec<String> {
    let mut servers = Vec::new();
    for line in content.lines() {
        let Some(rest) = line.strip_prefix("nameserver") else {
            continue;
        };
        let rest = rest.trim_start_matches([' ', '\t']);
        if rest.is_empty() {
            continue;
        }
        let server = rest.split('#').next().unwrap_or(rest).trim_end();
        if (server.contains(':') && show_type & DNS_IPV6 == 0)
            || (server.contains('.') && show_type & DNS_IPV4 == 0)
        {
            continue;
        }
        servers.push(server.to_string());
    }
    servers
}

#[cfg(test)]
fn parse_resolv_content(content: &str) -> Vec<String> {
    parse_resolv_content_filtered(content, DNS_BOTH)
}

fn from_conf_with(path: &str, show_type: u8) -> Option<Vec<String>> {
    let content = util::read_file(path)?;
    Some(parse_resolv_content_filtered(&content, show_type))
}

fn detect_with(options: &DnsOptions) -> Result<Vec<String>, &'static str> {
    let mut servers = from_conf_with("/etc/resolv.conf", options.show_type).ok_or("fopen(path, r) failed")?;

    let find_stub = servers.is_empty() && options.show_type == DNS_IPV6;
    if find_stub {
        // No IPv6 servers found: check whether resolv.conf points at a
        // local IPv4 stub (systemd-resolved / NetworkManager).
        if let Some(stub) = from_conf_with("/etc/resolv.conf", DNS_IPV4) {
            servers = stub;
        }
    }

    // Managed by systemd-resolved or NetworkManager: their own resolv.conf
    // lists the real servers.
    if servers.len() == 1 {
        let managed = match servers[0].as_str() {
            "127.0.0.53" => Some("/run/systemd/resolve/resolv.conf"),
            "127.0.0.1" => Some("/var/run/NetworkManager/resolv.conf"),
            _ => None,
        };
        if let Some(path) = managed
            && let Some(real) = from_conf_with(path, options.show_type)
        {
            return Ok(real);
        }
    }

    if find_stub {
        servers.clear();
    }

    if servers.is_empty() {
        for path in [
            "/run/resolvconf/resolv.conf",
            "/var/run/dnsmasq/resolv.conf",
            "/etc/resolv.conf.openresolv",
        ] {
            if let Some(fallback) = from_conf_with(path, options.show_type)
                && !fallback.is_empty()
            {
                return Ok(fallback);
            }
        }
    }

    Ok(servers)
}



pub fn run(instance: &Instance) -> Vec<Row> {
    let options = DnsOptions::from_instance(instance);
    let mut errors: Vec<Row> = options
        .errors
        .iter()
        .map(|error| Row::error(instance.display_name("dns"), error.clone()))
        .collect();
    let Ok(servers) = detect_with(&options) else {
        // ffPrintError is gated behind --show-errors, off by default.
        return errors;
    };
    if servers.is_empty() {
        return errors;
    }

    // IPv4 addresses first, then IPv6.
    let mut value = Vec::new();
    for server in &servers {
        if server.contains('.') {
            value.push(server.clone());
        }
    }
    for server in &servers {
        if server.contains(':') {
            value.push(server.clone());
        }
    }
    let joined = value.join(" ");
    if let Some(format) = crate::modules::entry_format(instance.entry) {
        let args = [
            crate::format_args::FormatArg { name: "result", value: crate::format_args::ArgValue::Str(&joined) },
        ];
        let rendered = crate::format_args::parse_format_string(
            format, &args, args.len() as u32, &crate::format_args::EngineEnv::new(instance));
        errors.push(Row::new(instance.display_name("dns"), rendered));
        return errors;
    }
    errors.push(Row::new(instance.display_name("dns"), joined));
    errors
}



/// ffGenerateDNSJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    match detect_with(&DnsOptions::from_instance(instance)) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(servers) => {
            let mut arr = Json::Array(Vec::new());
            for server in servers {
                arr.push_value(Json::Str(server));
            }
            JsonOutcome::Result(arr)
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_nameserver_lines() {
        let conf = "\
# comment
nameserver 127.0.0.53
nameserver\t1.1.1.1 # cloudflare
nameserver 2606:4700:4700::1111
search lan
nameserver
";
        assert_eq!(
            super::parse_resolv_content(conf),
            ["127.0.0.53", "1.1.1.1", "2606:4700:4700::1111"]
        );
    }
}
