#![forbid(unsafe_code)]
//! xdg-desktop-portal `RemoteDesktop` text delivery backend for `odeyoh`.
//!
//! This is the last-resort fallback for desktops without an input-method
//! backend: it creates a `RemoteDesktop` portal session with keyboard access,
//! then injects each character as an X11/XKB keysym press/release pair via
//! `NotifyKeyboardKeysym`. The first delivery triggers the desktop's remote
//! desktop permission dialog; the session is reused until it fails or the
//! delivery is dropped.
//!
//! ```no_run
//! use odeyoh_core::TextSink;
//! use odeyoh_portal::PortalTextDelivery;
//!
//! let mut delivery = PortalTextDelivery::connect()?;
//! delivery.deliver("hola desde el portal")?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod delivery;
mod keysym;

pub use delivery::{PortalError, PortalTextDelivery};
