//! Host identity and capabilities shared by the UI and native services.
pub mod applications;
pub mod container;
pub mod device;

mod identity;
pub mod storage;

pub use identity::{AppUpdates, Capabilities, HostOs, PlatformInfo, SessionCompletion, current, from_os_arch};
