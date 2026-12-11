//! How the window is drawn.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RendererChoice {
    Auto,
    Gpu,
    Gdi,
}

impl std::str::FromStr for RendererChoice {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "gpu" => Ok(Self::Gpu),
            "gdi" => Ok(Self::Gdi),
            other => Err(format!(
                "unknown renderer \"{other}\" (use auto, gpu or gdi)"
            )),
        }
    }
}

settings! {
    RenderSettings {
        /// "auto" draws with the GPU and falls back to GDI; "gpu" or "gdi" forces one.
        renderer: RendererChoice, "renderer", RendererChoice::Auto;
    }
}
