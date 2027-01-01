#![forbid(unsafe_code)]
//! IBus text delivery backend for `odeyoh`.
//!
//! [`IbusTextDelivery`] speaks the IBus D-Bus protocol directly over `zbus`:
//! it registers an `odeyoh` component/engine on the session's IBus private bus,
//! switches the global engine to it for one commit, emits `CommitText`, and
//! restores the user's previous engine.
//!
//! ```no_run
//! use odeyoh_core::TextSink;
//! use odeyoh_ibus::IbusTextDelivery;
//!
//! let mut delivery = IbusTextDelivery::connect()?;
//! delivery.deliver("hola desde odeyoh")?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod address;
mod delivery;
mod protocol;
mod service;

pub use delivery::{IbusError, IbusTextDelivery};
pub use protocol::ENGINE_NAME;
