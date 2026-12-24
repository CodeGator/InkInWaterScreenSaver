//! The graphics device that every window shares.

use std::sync::{Arc, OnceLock};

pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// The first error the device reported.
    failure: Arc<OnceLock<String>>,
}

impl Gpu {
    pub fn new() -> Result<Self, String> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(descriptor);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| format!("No usable graphics adapter: {e}"))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(|e| format!("The graphics device failed to start: {e}"))?;

        // Left to itself, wgpu panics on an error. Keep it, to be reported
        // once the screen has been given back.
        let failure = Arc::new(OnceLock::new());
        let first = Arc::clone(&failure);
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            let _ = first.set(error.to_string());
        }));

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            failure,
        })
    }

    /// Fails with the first error the device has reported, if it has reported any.
    pub fn check(&self) -> Result<(), String> {
        match self.failure.get() {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }
}

/// The shader writes colors ready to show, so a target that would brighten them again is avoided.
pub fn pick_format(
    offered: &[wgpu::TextureFormat],
    otherwise: wgpu::TextureFormat,
) -> wgpu::TextureFormat {
    use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
    offered
        .iter()
        .copied()
        .find(|format| matches!(format, Bgra8Unorm | Rgba8Unorm))
        .unwrap_or(otherwise)
}
