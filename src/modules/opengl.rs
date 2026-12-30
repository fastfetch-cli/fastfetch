//! `opengl` module: the GL_VERSION string from a headless context,
//! ported from detection/opengl (EGL path). Upstream dlopens libEGL and
//! creates a surfaceless pbuffer context; this port runs eglinfo (which
//! creates the same kind of context surfacelessly) and falls back to
//! glxinfo -B when eglinfo is absent. The GLX fallback upstream needs a
//! full X11 ABI surface and is not ported as a library path.

use crate::{
    instance::Instance,
    json::{Json, JsonOutcome},
    modules::Row,
    process::{self, OutputStream, StdinMode},
};

pub struct OpenGLResult {
    version: String,
    renderer: String,
    vendor: String,
    slv: String,
    library: String,
}

/// First value of a "key: value" / "key = value" line in tool output.
fn find_value<'a>(text: &'a str, keys: &[&str]) -> Option<&'a str> {
    for line in text.lines() {
        let line = line.trim();
        for key in keys {
            if let Some(rest) = line.strip_prefix(key) {
                let rest = rest.trim_start();
                if let Some(value) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) {
                    return Some(value.trim());
                }
            }
        }
    }
    None
}

/// Parse eglinfo output: EGL version plus the first OpenGL core-profile
/// vendor/renderer/version/shading-language lines.
fn parse_egl_info(text: &str) -> Option<OpenGLResult> {
    let version = find_value(text, &["OpenGL core profile version"])?;
    Some(OpenGLResult {
        version: version.to_string(),
        renderer: find_value(text, &["OpenGL core profile renderer"]).unwrap_or("").to_string(),
        vendor: find_value(text, &["OpenGL core profile vendor"]).unwrap_or("").to_string(),
        slv: find_value(text, &["OpenGL core profile shading language version"])
            .unwrap_or("")
            .to_string(),
        library: format!(
            "EGL {}",
            find_value(text, &["EGL version string", "EGL API version"]).unwrap_or("")
        ),
    })
}

/// Parse glxinfo -B output (no EGL version available there).
fn parse_glx_info(text: &str) -> Option<OpenGLResult> {
    let version = find_value(text, &["OpenGL version string"])?;
    Some(OpenGLResult {
        version: version.to_string(),
        renderer: find_value(text, &["OpenGL renderer string"]).unwrap_or("").to_string(),
        vendor: find_value(text, &["OpenGL vendor string"]).unwrap_or("").to_string(),
        slv: find_value(text, &["OpenGL shading language version string"])
            .unwrap_or("")
            .to_string(),
        library: "EGL ".to_string(),
    })
}

fn run_tool(program: &str, args: &[&str], timeout_ms: i32) -> Option<String> {
    // Exit status is ignored: eglinfo exits non-zero when one platform
    // probe fails but still prints usable sections for the others, and
    // the parse step decides whether the output is usable at all.
    let mut argv = Vec::with_capacity(args.len() + 1);
    argv.push(program);
    argv.extend_from_slice(args);
    let output = process::run(&argv, OutputStream::Stdout, StdinMode::Null, timeout_ms).ok()?;
    let text = String::from_utf8_lossy(&output.output).into_owned();
    (!text.trim().is_empty()).then_some(text)
}

/// ffDetectOpenGL via eglinfo, falling back to glxinfo -B.
fn detect(timeout_ms: i32) -> Result<OpenGLResult, &'static str> {
    if let Some(text) = run_tool("eglinfo", &[], timeout_ms)
        && let Some(result) = parse_egl_info(&text)
    {
        return Ok(result);
    }
    if let Some(text) = run_tool("glxinfo", &["-B"], timeout_ms)
        && let Some(result) = parse_glx_info(&text)
    {
        return Ok(result);
    }
    // Keep upstream's loader error string so the hidden error row and
    // JSON error match when no EGL tooling is present.
    Err("dlopen(libEGL.so) failed")
}

pub fn run(instance: &Instance) -> Vec<Row> {
    match detect(instance.processing_timeout) {
        // The detection error rows are hidden by default.
        Err(_) => Vec::new(),
        Ok(result) => {
            if let Some(format) = crate::modules::entry_format(instance.entry) {
                let args = [
                    crate::format_args::FormatArg { name: "version", value: crate::format_args::ArgValue::Str(&result.version) },
                    crate::format_args::FormatArg { name: "renderer", value: crate::format_args::ArgValue::Str(&result.renderer) },
                    crate::format_args::FormatArg { name: "vendor", value: crate::format_args::ArgValue::Str(&result.vendor) },
                    crate::format_args::FormatArg { name: "slv", value: crate::format_args::ArgValue::Str(&result.slv) },
                    crate::format_args::FormatArg { name: "library", value: crate::format_args::ArgValue::Str(&result.library) },
                ];
                let value = crate::format_args::parse_format_string(
                    format,
                    &args,
                    args.len() as u32,
                    &crate::format_args::EngineEnv::new(instance),
                );
                return vec![Row::new(instance.display_name("opengl"), value)];
            }
            vec![Row::new(instance.display_name("opengl"), result.version)]
        },
    }
}

/// ffGenerateOpenGLJsonResult.
pub fn json(instance: &Instance) -> JsonOutcome {
    match detect(instance.processing_timeout) {
        Err(error) => JsonOutcome::Error(error.to_string()),
        Ok(result) => {
            let mut obj = Json::obj();
            obj.push("version", result.version);
            obj.push("renderer", result.renderer);
            obj.push("vendor", result.vendor);
            obj.push("slv", result.slv);
            obj.push("library", result.library);
            JsonOutcome::Result(obj)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_egl_info, parse_glx_info};

    #[test]
    fn parses_eglinfo_core_profile_lines() {
        let text = "EGL version string: 1.5\nOpenGL core profile vendor: NVIDIA Corporation\nOpenGL core profile renderer: NVIDIA GeForce RTX 3050 OEM/PCIe/SSE2\nOpenGL core profile version: 4.6.0 NVIDIA 620.85.02\nOpenGL core profile shading language version: 4.60 NVIDIA\n";
        let result = parse_egl_info(text).unwrap_or_else(|| panic!("egl parse"));
        assert_eq!(result.version, "4.6.0 NVIDIA 620.85.02");
        assert_eq!(result.vendor, "NVIDIA Corporation");
        assert_eq!(result.library, "EGL 1.5");
    }

    #[test]
    fn parses_glxinfo_b_lines() {
        let text = "OpenGL vendor string: Mesa\nOpenGL renderer string: llvmpipe\nOpenGL version string: 4.5\nOpenGL shading language version string: 4.50\n";
        let result = parse_glx_info(text).unwrap_or_else(|| panic!("glx parse"));
        assert_eq!(result.version, "4.5");
        assert_eq!(result.library, "EGL ");
    }
}
