use std::time::{Duration, Instant};

use odeyoh_core::{SinkError, TextSink};
use thiserror::Error;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry;
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_misc::zwp_input_method_v2::client::zwp_input_method_manager_v2::ZwpInputMethodManagerV2;
use wayland_protocols_misc::zwp_input_method_v2::client::zwp_input_method_v2::{
    self, ZwpInputMethodV2,
};

/// Maximum UTF-8 payload in one `commit_string` request (protocol limit).
pub const MAX_COMMIT_BYTES: usize = 4_000;

/// Errors from the Wayland text-delivery backend.
#[derive(Debug, Error)]
pub enum InputError {
    #[error("failed to connect to Wayland: {0}")]
    Connect(String),

    #[error("compositor does not support {0}")]
    Unsupported(&'static str),

    #[error("Wayland protocol error: {0}")]
    Wayland(String),

    #[error("Wayland input method is unavailable")]
    Unavailable,

    #[error("no active text input using the Wayland input method (waited {waited:?})")]
    NotActive { waited: Duration },
}

/// Split text into chunks of at most `max_bytes` UTF-8 bytes without ever
/// splitting a code point. A single code point larger than `max_bytes` is
/// emitted as its own chunk (only possible for very small limits).
pub fn chunk_text(text: &str, max_bytes: usize) -> Vec<&str> {
    let max_bytes = max_bytes.max(1);
    let mut chunks = Vec::new();
    let mut chunk_start = 0;
    let mut current_len = 0;

    for (index, ch) in text.char_indices() {
        let char_len = ch.len_utf8();
        if current_len > 0 && current_len + char_len > max_bytes {
            chunks.push(&text[chunk_start..index]);
            chunk_start = index;
            current_len = 0;
        }
        current_len += char_len;
    }

    if chunk_start < text.len() {
        chunks.push(&text[chunk_start..]);
    }

    chunks
}

#[derive(Debug, Default)]
struct WaylandState {
    active: bool,
    done_count: u32,
    unavailable: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &WlSeat,
        _event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpInputMethodManagerV2, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpInputMethodManagerV2,
        _event: <ZwpInputMethodManagerV2 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpInputMethodV2, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _proxy: &ZwpInputMethodV2,
        event: zwp_input_method_v2::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwp_input_method_v2::Event::Activate => state.active = true,
            zwp_input_method_v2::Event::Deactivate => state.active = false,
            zwp_input_method_v2::Event::Done => {
                state.done_count = state.done_count.wrapping_add(1);
            }
            zwp_input_method_v2::Event::Unavailable => {
                state.active = false;
                state.unavailable = true;
            }
            _ => {}
        }
    }
}

/// Native Wayland text delivery through `zwp_input_method_v2`.
///
/// This works on compositors that expose `zwp_input_method_manager_v2`
/// (wlroots-family compositors such as Sway/Hyprland and COSMIC). It commits
/// arbitrary UTF-8 text without synthetic keystrokes or touching the
/// clipboard. The input method object must be active, which happens when a
/// focused text input supports the Wayland input-method protocol; callers can
/// wait for activation with [`Self::commit_text`].
pub struct WaylandInputMethod {
    connection: Connection,
    queue: EventQueue<WaylandState>,
    state: WaylandState,
    input_method: ZwpInputMethodV2,
}

impl WaylandInputMethod {
    /// Connect to the Wayland display from the environment, bind
    /// `zwp_input_method_manager_v2`, and create an input method for seat 1.
    pub fn connect() -> Result<Self, InputError> {
        let connection =
            Connection::connect_to_env().map_err(|error| InputError::Connect(error.to_string()))?;
        let (globals, event_queue) = registry_queue_init::<WaylandState>(&connection)
            .map_err(|error| InputError::Connect(error.to_string()))?;
        let qh = event_queue.handle();

        let manager: ZwpInputMethodManagerV2 = globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| InputError::Unsupported("zwp_input_method_manager_v2"))?;
        let seat: WlSeat = globals
            .bind(&qh, 1..=9, ())
            .map_err(|_| InputError::Unsupported("wl_seat"))?;

        let input_method = manager.get_input_method(&seat, &qh, ());

        let mut this = Self {
            connection,
            queue: event_queue,
            state: WaylandState::default(),
            input_method,
        };
        this.roundtrip()?;
        Ok(this)
    }

    /// Whether the compositor currently has this input method active for a
    /// focused text input.
    pub fn is_active(&self) -> bool {
        self.state.active
    }

    /// Wait up to `timeout` for the compositor to activate the input method
    /// and send the initial `done` event.
    pub fn wait_for_active(&mut self, timeout: Duration) -> Result<(), InputError> {
        let deadline = Instant::now() + timeout;

        loop {
            self.roundtrip()?;
            if self.state.unavailable {
                return Err(InputError::Unavailable);
            }
            if self.state.active && self.state.done_count > 0 {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(InputError::NotActive { waited: timeout });
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Commit UTF-8 text to the focused text input, waiting up to `wait` for
    /// activation. Text longer than 4000 bytes is sent in UTF-8-safe chunks.
    pub fn commit_text(&mut self, text: &str, wait: Duration) -> Result<(), InputError> {
        if text.is_empty() {
            return Ok(());
        }

        self.wait_for_active(wait)?;

        for chunk in chunk_text(text, MAX_COMMIT_BYTES) {
            self.roundtrip()?;
            if self.state.unavailable {
                return Err(InputError::Unavailable);
            }
            if !self.state.active {
                return Err(InputError::NotActive { waited: wait });
            }

            self.input_method.commit_string(chunk.to_owned());
            self.input_method.commit(self.state.done_count);
            self.connection
                .flush()
                .map_err(|error| InputError::Wayland(error.to_string()))?;

            // Let the compositor apply the commit and, if it emits another
            // done event, update the serial before the next chunk.
            self.roundtrip()?;
        }

        Ok(())
    }

    fn roundtrip(&mut self) -> Result<(), InputError> {
        self.queue
            .roundtrip(&mut self.state)
            .map_err(|error| InputError::Wayland(error.to_string()))?;
        Ok(())
    }
}

impl TextSink for WaylandInputMethod {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
        self.commit_text(text, Duration::from_secs(2))
            .map_err(|error| SinkError::failed(error.to_string()))
    }
}
