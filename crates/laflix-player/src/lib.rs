//! LAFLIX playback engine: mpv discovery, JSON IPC control, event stream.
//!
//! The public contract is defined in `docs/INTERNAL_CONTRACTS.md` under
//! `laflix-player`. Everything here is self-contained: the engine spawns a
//! dedicated mpv process with its own IPC endpoint, observes playback
//! properties into an [`MpvSnapshot`], and forwards lifecycle events through a
//! broadcast channel.

pub mod discover;
pub mod engine;
pub mod protocol;
pub mod types;

pub use discover::{discover_mpv, discover_mpv_in, mpv_version};
pub use engine::MpvEngine;
pub use protocol::{
    apply_demuxer_cache_state, apply_end_file, apply_property_change, build_load_args,
    build_load_options, format_http_headers, format_number, initial_snapshot,
    parse_current_track, parse_track_list, reset_for_load, MAX_LINE_BYTES,
};
pub use types::{MpvEvent, MpvLoadOptions, MpvSnapshot};
