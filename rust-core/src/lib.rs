//! Lucide P2P core (`lucide_core`).
//!
//! Phase 1: UniFFI `LucideNode` start / account_id / health_check surface plus
//! the raw JNI `nativePing()` bridge.

pub mod ffi;

pub use ffi::{CoreError, LucideNode, NodeConfig};

uniffi::setup_scaffolding!();
