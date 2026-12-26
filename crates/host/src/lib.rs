//! Picks the adapter for the target OS, so binaries contain no `cfg`.

use cairn_platform::PlatformAdapter;
use std::sync::Arc;

#[cfg(windows)]
pub fn adapter() -> Arc<dyn PlatformAdapter> {
    Arc::new(cairn_platform_windows::WindowsAdapter)
}

#[cfg(target_os = "macos")]
pub fn adapter() -> Arc<dyn PlatformAdapter> {
    Arc::new(cairn_platform_macos::MacosAdapter)
}

#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("Cairn supports Windows and macOS only");
