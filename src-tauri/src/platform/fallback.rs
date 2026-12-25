//! Lets the crate compile on platforms that are not supported yet: no GPU detection.

use crate::hardware::Gpu;

pub const ENGINE_BINARY: &str = "llama-server";
pub const IMAGE_BINARY: &str = "image/sd-cli";

pub fn detect_gpus() -> Vec<Gpu> {
    Vec::new()
}

pub fn prepare_command(_: &mut tokio::process::Command) {}

pub struct ChildGuard;

impl ChildGuard {
    pub fn attach(_: &tokio::process::Child) -> Option<Self> {
        Some(Self)
    }
}
