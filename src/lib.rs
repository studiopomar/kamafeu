#![allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::unnecessary_map_or,
    clippy::collapsible_if,
    dependency_on_unit_never_type_fallback,
    bindings_with_variant_name,
    unreachable_code
)]
#![allow(unknown_lints)]
#![allow(clippy::all)]
// Shared modules retain desktop-only branches in the WASM crate so project
// files and UI state remain compatible. Their inactive process/disk/window
// branches are intentionally not reachable on this target.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, deprecated, unused_variables))]

pub mod audio;
pub mod config;
pub mod copaiba;
pub mod copaiba_bridge;
pub mod dialogs;
pub mod discord_rpc;
pub mod drivers;
pub mod dsp;
pub mod extensions;
pub mod formats;
pub mod gui;
pub mod oto;
pub mod phonemizer;
pub mod project;
pub mod renderer;
pub mod terminal_log;
pub mod updater;
pub mod voicebank;

pub use audio::*;
pub use config::*;
pub use copaiba::*;
pub use dialogs::*;
pub use drivers::*;
pub use dsp::*;
pub use extensions::*;
pub use formats::*;
pub use gui::*;
pub use oto::*;
pub use phonemizer::*;
pub use project::*;
pub use renderer::*;

/// Public application version used by the native window, Android activity and
/// in-app version badge. Cargo remains the single source of truth.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Internal lineage codename, intentionally kept out of the primary branding.
pub const APP_CODENAME: &str = "Disco";
