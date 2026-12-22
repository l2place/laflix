//! BitTorrent streaming engine for LAFLIX.
//!
//! Wraps `librqbit` with a single-file, metadata-first, sequential streaming
//! workflow and exposes downloaded bytes through a localhost-only HTTP range
//! bridge. Uploads are compiled out (`disable-upload`) and never enabled at
//! runtime.

mod bridge;
mod engine;
mod hash;
mod media;
mod range;

pub use engine::TorrentEngine;
