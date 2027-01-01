#![forbid(unsafe_code)]
//! Fcitx5 text delivery backend for `odeyoh`.
//!
//! Fcitx5 does not expose an external text-commit interface, so `odeyoh` ships
//! a small Fcitx5 addon (`contrib/fcitx5/`) that connects to a per-user Unix
//! socket owned by [`FcitxTextDelivery`]. The addon commits text into the
//! currently focused Fcitx5 input context on request and refuses secure
//! (password/PIN) fields.
//!
//! ```no_run
//! use odeyoh_core::TextSink;
//! use odeyoh_fcitx::FcitxTextDelivery;
//!
//! let mut delivery = FcitxTextDelivery::bind()?;
//! delivery.deliver("hola desde fcitx5")?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod delivery;
mod protocol;

pub use delivery::{FcitxError, FcitxTextDelivery, default_socket_path};
