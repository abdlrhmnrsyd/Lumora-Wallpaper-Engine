use crate::renderers::{RendererConfig, WallpaperRenderer};
use anyhow::{anyhow, Result};
use tracing::info;

pub struct WebRenderer {
    url: Option<String>,
}

impl WebRenderer {
    pub fn new() -> Self {
        Self { url: None }
    }

    pub fn validate_html_path(path: &std::path::Path) -> Result<String> {
        if !path.exists() || !path.is_file() {
            return Err(anyhow!("HTML wallpaper file not found: {}", path.display()));
        }
        let canonical = std::fs::canonicalize(path)
            .map_err(|e| anyhow!("Failed to canonicalize HTML path: {}", e))?;
        Ok(format!("file:///{}", canonical.to_string_lossy().replace('\\', "/")))
    }
}

impl WallpaperRenderer for WebRenderer {
    fn name(&self) -> &'static str {
        "WebRenderer (WebView2)"
    }

    fn initialize(&mut self, config: &RendererConfig) -> Result<()> {
        let url = Self::validate_html_path(&config.file_path)?;
        info!(
            "WebRenderer validated isolated HTML wallpaper for {}: {}",
            config.monitor.id, url
        );
        self.url = Some(url);
        Ok(())
    }

    fn play(&mut self) -> Result<()> {
        Ok(())
    }

    fn pause(&mut self) {}

    fn resize(&mut self, _width: u32, _height: u32) {}

    fn dispose(&mut self) {
        self.url = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_html_path_missing() {
        let res = WebRenderer::validate_html_path(std::path::Path::new("non_existent_12345.html"));
        assert!(res.is_err());
    }
}
