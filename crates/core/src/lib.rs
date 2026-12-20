//! GTA VIsta engine. No UI code lives here; the CLI and the Tauri app are thin layers on top.
//!
//! - [`catalog`]: mods from all sources (official signed list, other lists, GitHub repos)
//! - [`detect`] and [`americas`]: finding builds, importing Americas Launcher's settings
//! - [`library`]: downloading, verifying and extracting mod versions
//! - [`engine`]: install, on/off, update, roll back, uninstall, safe mode, repair
//! - [`tx`]: the journal that makes every change undoable after a crash

pub mod americas;
pub mod archive;
pub mod catalog;
pub mod compat;
pub mod config;
pub mod crypto;
pub mod detect;
pub mod engine;
pub mod error;
pub mod extras;
pub mod forge;
pub mod guess;
pub mod ini;
pub mod library;
pub mod lists;
pub mod model;
pub mod net;
mod ownership;
pub mod paths;
pub mod rules;
pub mod session;
pub mod state;
pub mod tx;
pub mod validate;

pub use error::{Error, Result};

/// The application's code name, used for data folders such as `%LOCALAPPDATA%\GTAVista`.
pub const APP_ID: &str = "GTAVista";

/// Version of the engine, taken from the workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Built-in build definitions (same format as the registry's `builds.json`).
pub const DEFAULT_BUILDS: &str = include_str!("../data/builds.json");
