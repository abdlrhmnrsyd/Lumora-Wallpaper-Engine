use crate::renderers::{RendererConfig, WallpaperRenderer};
use anyhow::{anyhow, Result};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tracing::info;

pub struct ShaderRenderer {
    paused: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    adapter_name: Option<String>,
}

impl ShaderRenderer {
    pub fn new() -> Self {
        Self {
            paused: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            adapter_name: None,
        }
    }

    pub fn validate_wgsl(source: &str) -> Result<()> {
        if source.trim().is_empty() {
            return Err(anyhow!("WGSL shader source is empty"));
        }
        if !source.contains("@fragment") && !source.contains("@compute") {
            return Err(anyhow!("WGSL shader must contain @fragment or @compute entry point"));
        }
        Ok(())
    }
}

impl WallpaperRenderer for ShaderRenderer {
    fn name(&self) -> &'static str {
        "ShaderRenderer (wgpu)"
    }

    fn initialize(&mut self, config: &RendererConfig) -> Result<()> {
        let source = std::fs::read_to_string(&config.file_path)
            .map_err(|e| anyhow!("Failed to read WGSL shader: {}", e))?;
        Self::validate_wgsl(&source)?;

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
            ..Default::default()
        });

        let adapter = tokio::runtime::Runtime::new()?
            .block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
            }))
            .ok_or_else(|| anyhow!("No compatible wgpu GPU adapter found"))?;

        let info = adapter.get_info();
        self.adapter_name = Some(format!("{} ({:?})", info.name, info.backend));
        info!(
            "ShaderRenderer initialized on adapter: {} ({:?})",
            info.name, info.backend
        );
        Ok(())
    }

    fn play(&mut self) -> Result<()> {
        self.paused.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn pause(&mut self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    fn resize(&mut self, _width: u32, _height: u32) {}

    fn dispose(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wgsl_validation() {
        assert!(ShaderRenderer::validate_wgsl("").is_err());
        assert!(ShaderRenderer::validate_wgsl("fn helper() {}").is_err());
        assert!(ShaderRenderer::validate_wgsl("@fragment fn fs_main() -> @location(0) vec4<f32> { return vec4(1.0); }").is_ok());
    }
}
