//! bmac's own Google client (ADR-006). Every request goes through [`crate::http`], and every token stays in a
//! [`crate::keychain::Secret`].

pub mod auth;
pub mod device;
pub mod proto;
