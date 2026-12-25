//! Everything that differs between operating systems lives behind this module.
//! To add macOS: create `macos.rs` with the same items and select it here.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{detect_gpus, prepare_command, ChildGuard, ENGINE_BINARY, IMAGE_BINARY};

#[cfg(not(windows))]
mod fallback;
#[cfg(not(windows))]
pub use self::fallback::{detect_gpus, prepare_command, ChildGuard, ENGINE_BINARY, IMAGE_BINARY};
