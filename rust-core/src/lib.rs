//! Lucide P2P core (`lucide_core`).
//!
//! UniFFI `LucideNode` surface, Android `JNI_OnLoad` DNS hook, PQ-Hybrid E2EE,
//! `iroh` P2P transport, and real BIP-39 + Ed25519 device identity.

pub mod e2ee;
pub mod ffi;
pub mod identity;
pub mod mls;
pub mod network;
pub mod service_node;

pub use ffi::{CoreError, LucideNode, NodeConfig};
pub use identity::IdentityKeys;

uniffi::setup_scaffolding!();
