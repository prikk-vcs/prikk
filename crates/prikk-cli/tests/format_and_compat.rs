//! Format and compat, grouped (0.55.0 G2 Part B). Each module below was
//! its own top-level test binary before this round; the file is unchanged, only its location
//! and this grouping file's `mod` line are new. See the module's own file under
//! `tests/format_and_compat/` for its own doc comment.

#[path = "format_and_compat/k4_a_lost_format_marker.rs"]
mod k4_a_lost_format_marker;
#[path = "format_and_compat/p4_a_damaged_marker.rs"]
mod p4_a_damaged_marker;
#[path = "format_and_compat/rfc136_anchored_text.rs"]
mod rfc136_anchored_text;
#[path = "format_and_compat/rfc136_derivation_gate.rs"]
mod rfc136_derivation_gate;
#[path = "format_and_compat/rfc136_seal_block_byte_identity.rs"]
mod rfc136_seal_block_byte_identity;
#[path = "format_and_compat/rfc136_verified_record.rs"]
mod rfc136_verified_record;
#[path = "format_and_compat/rfc156_format_7.rs"]
mod rfc156_format_7;
#[path = "format_and_compat/s2p3_format_9.rs"]
mod s2p3_format_9;
#[path = "format_and_compat/series1b_unsupported_repository_format_refusal_id.rs"]
mod series1b_unsupported_repository_format_refusal_id;
#[path = "support/mod.rs"]
mod support;
#[path = "format_and_compat/u1_format_8.rs"]
mod u1_format_8;
#[path = "format_and_compat/u2_content_half.rs"]
mod u2_content_half;
#[path = "format_and_compat/u4_artifact_format.rs"]
mod u4_artifact_format;
#[path = "format_and_compat/u4b_refusal_ids.rs"]
mod u4b_refusal_ids;
#[path = "format_and_compat/u5_unicode_paths_end_to_end.rs"]
mod u5_unicode_paths_end_to_end;
#[path = "format_and_compat/v062s1p1_init_at_a_format.rs"]
mod v062s1p1_init_at_a_format;
#[path = "format_and_compat/v062s1p2_init_k_rows.rs"]
mod v062s1p2_init_k_rows;
