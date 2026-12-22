//! Stream providers for LAFLIX.
//!
//! Every provider implements [`StreamProvider`] and returns normalized
//! [`laflix_core::StreamCandidate`] values. Nothing above this crate touches raw
//! Stremio payloads or provider-specific config formats.
//!
//! - [`AddonStreamsProvider`]: one instance fanning out to every enabled add-on
//!   exposing a `stream` resource, normalized by [`normalize_stremio_stream`].
//! - [`DirectUrlProvider`]: user-configured URL entries / templates.
//! - [`LocalLibraryProvider`]: local folders scanned and matched by filename.
//! - [`ProviderRegistry::build`]: assembles the provider list for a request.

mod addon_streams;
mod direct_url;
mod fnv;
mod language;
mod local_library;
mod normalize;
mod registry;
mod request;

pub use addon_streams::AddonStreamsProvider;
pub use direct_url::DirectUrlProvider;
pub use fnv::{fnv1a64, short_hash};
pub use language::{
    canonical_language, language_definition, language_forms, LanguageDef, LANGUAGES,
};
pub use local_library::LocalLibraryProvider;
pub use normalize::normalize_stremio_stream;
pub use registry::{build_provider, validate_provider_record, ProviderRegistry};
pub use request::{ProviderRequest, StreamProvider};
