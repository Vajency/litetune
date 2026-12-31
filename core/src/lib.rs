//! Core logic for LiteTune: library model, folder scanning, playlists and queue rules.
//! This crate has no GUI or audio dependencies, so its tests run on any platform.

pub mod autoplay;
pub mod model;
pub mod online;
pub mod queue;
pub mod scan;
pub mod spotify;
pub mod spotify_match;
pub mod store;
pub mod util;

pub use autoplay::*;
pub use model::*;
pub use online::*;
pub use queue::*;
pub use scan::*;
pub use spotify::*;
pub use spotify_match::*;
pub use store::*;
pub use util::*;

#[cfg(test)]
#[path = "spotify_tests.rs"]
mod spotify_tests;
