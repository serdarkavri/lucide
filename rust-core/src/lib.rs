//! Lucide P2P core (`lucide_core`).
//!
//! UniFFI `LucideNode` start / account_id / health_check surface plus the raw
//! JNI `nativePing()` bridge, and real BIP-39 + Ed25519 device identity
//! (Phase 3.1, see `identity`).

pub mod e2ee;
pub mod ffi;
pub mod identity;
pub mod network;
pub mod service_node;

pub use ffi::{CoreError, LucideNode, NodeConfig};
pub use identity::IdentityKeys;

uniffi::setup_scaffolding!();
