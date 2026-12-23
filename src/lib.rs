//! LUDOrust - a classic Ludo board game with a pure-Rust software renderer.
//!
//! The crate is split into a platform-independent game core, renderer and UI
//! (`App`), plus a small Android NativeActivity backend.

pub mod ai;
pub mod app;
pub mod audio;
pub mod game;
pub mod render;
pub mod rng;
pub mod text;
pub mod text_atlas;
pub mod theme;
pub mod ui;

#[cfg(target_os = "android")]
pub mod audio_android;
#[cfg(target_os = "android")]
pub mod platform;
