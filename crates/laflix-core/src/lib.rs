//! Core domain types for LAFLIX.
//!
//! Everything that crosses a crate boundary — media metadata, add-on manifests,
//! normalized stream candidates, library state, settings and player state — is
//! defined here so the crates stay decoupled and the JSON contract with the
//! frontend is generated from one place.

pub mod config;
pub mod error;
pub mod models;

pub use config::{AppPaths, CatalogRef, HomeConfig, HomeRowConfig, HomeRowSource};
pub use error::{LaflixError, Result};
pub use models::*;
