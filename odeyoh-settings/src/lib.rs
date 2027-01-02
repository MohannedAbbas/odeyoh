#![forbid(unsafe_code)]
//! Reference settings and indicator app for `odeyoh`.
//!
//! The GUI (feature `gui`, default) is a thin GTK4/libadwaita layer over the
//! testable modules in this crate:
//!
//! - [`daemon`] talks to an `odeyoh` daemon control socket;
//! - [`config`] reads and writes `$XDG_CONFIG_HOME/odeyoh/odeyohd.env`;
//! - [`models`] summarizes locally installed and missing ASR models.

pub mod config;
pub mod daemon;
pub mod models;

#[cfg(feature = "gui")]
mod tray;
#[cfg(feature = "gui")]
pub mod ui;
