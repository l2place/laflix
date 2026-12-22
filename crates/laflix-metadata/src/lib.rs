//! Metadata and catalog engine for LAFLIX.
//!
//! [`MetadataEngine`] turns installed Stremio add-ons into normalized
//! `laflix-core` catalogs, metadata detail pages and merged search results,
//! with TTL caching through the [`MetadataCache`] boundary.
//!
//! - [`NoopCache`]: default when no persistent cache is wired
//! - [`MemoryCache`]: TTL-aware in-memory cache for tests/dev

mod cache;
mod engine;

pub use cache::{MemoryCache, MetadataCache, NoopCache};
pub use engine::MetadataEngine;
