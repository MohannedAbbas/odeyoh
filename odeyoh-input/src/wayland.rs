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

use crate::virtual_keyboard::WaylandVirtualKeyboard;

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

    #[error("cannot build an empty virtual-keyboard keymap")]
    EmptyKeymap,

    #[error("too many characters for one virtual-keyboard keymap: {count} (maximum {max})")]
    TooManyCharacters { count: usize, max: usize },

    #[error("character {0:?} cannot be typed with the virtual keyboard")]
    UnsupportedChar(char),

    #[error("focus changed during recording; refusing to insert text into a different window")]
    FocusChanged,
}

/// Opaque focus identity captured when a dictation session starts and checked
/// again before delivery. Only `zwp_input_method_v2` exposes enough state to
/// detect focus changes: `active` means an IME-aware text input was focused,
/// and `generation` changes on every activation, so moving between two text
/// inputs invalidates the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusToken {
    active: bool,
    generation: u64,
}

impl FocusToken {
    /// Token used when no input method is active (for example, only the
    /// virtual-keyboard fallback is available). It cannot detect focus changes
    /// between non-IME clients.
    pub fn unfocused() -> Self {
        Self {
            active: false,
            generation: 0,
        }
    }

    /// Whether this token refers to an active IME-aware text input.
    pub fn is_ime_focused(&self) -> bool {
        self.active
    }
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
    generation: u64,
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
            zwp_input_method_v2::Event::Activate => {
                state.active = true;
                state.generation = state.generation.wrapping_add(1);
            }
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

    /// Drain pending events and return the current focus token for this input
    /// method. An active IME text input gets a generation-specific token;
    /// otherwise the token is [`FocusToken::unfocused`].
    pub fn focus_token(&mut self) -> Result<FocusToken, InputError> {
        self.roundtrip()?;
        if self.state.active && !self.state.unavailable {
            Ok(FocusToken {
                active: true,
                generation: self.state.generation,
            })
        } else {
            Ok(FocusToken::unfocused())
        }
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

/// Which Wayland delivery path actually inserted the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryMethod {
    InputMethod,
    VirtualKeyboard,
}

/// Automatic Wayland delivery: prefer `zwp_input_method_v2` (arbitrary
/// Unicode, no key events), and fall back to `zwp_virtual_keyboard_v1` when no
/// text input activates the input method (terminals, non-IME clients).
///
/// The virtual keyboard connection is created lazily on first fallback.
pub struct WaylandTextDelivery {
    input_method: Option<WaylandInputMethod>,
    virtual_keyboard: Option<WaylandVirtualKeyboard>,
}

impl WaylandTextDelivery {
    /// Connect using whichever Wayland protocol is available. If neither is
    /// available, the input-method connection error is returned.
    pub fn connect() -> Result<Self, InputError> {
        match WaylandInputMethod::connect() {
            Ok(input_method) => Ok(Self {
                input_method: Some(input_method),
                virtual_keyboard: None,
            }),
            Err(input_method_error) => match WaylandVirtualKeyboard::connect() {
                Ok(virtual_keyboard) => Ok(Self {
                    input_method: None,
                    virtual_keyboard: Some(virtual_keyboard),
                }),
                Err(_) => Err(input_method_error),
            },
        }
    }

    /// Commit only through the input-method protocol. Fails with `NotActive`
    /// if no compatible text input is focused.
    pub fn commit_via_input_method(
        &mut self,
        text: &str,
        wait: Duration,
    ) -> Result<(), InputError> {
        let input_method = self
            .input_method
            .as_mut()
            .ok_or(InputError::Unsupported("zwp_input_method_manager_v2"))?;
        input_method.commit_text(text, wait)
    }

    /// Type only through the virtual keyboard.
    pub fn commit_via_virtual_keyboard(
        &mut self,
        text: &str,
        key_delay: Duration,
    ) -> Result<(), InputError> {
        let virtual_keyboard = self.ensure_virtual_keyboard()?;
        virtual_keyboard.type_text(text, key_delay)
    }

    /// Prefer the input method (waiting up to `wait` for activation), then
    /// fall back to the virtual keyboard. Returns `Ok(None)` for empty text.
    pub fn commit_text(
        &mut self,
        text: &str,
        wait: Duration,
    ) -> Result<Option<DeliveryMethod>, InputError> {
        if text.is_empty() {
            return Ok(None);
        }

        if let Some(input_method) = self.input_method.as_mut() {
            match input_method.commit_text(text, wait) {
                Ok(()) => return Ok(Some(DeliveryMethod::InputMethod)),
                Err(InputError::NotActive { .. } | InputError::Unavailable) => {
                    // No IME-aware text input is focused; use the virtual keyboard.
                }
                Err(error) => return Err(error),
            }
        }

        self.commit_via_virtual_keyboard(text, Duration::from_millis(2))?;
        Ok(Some(DeliveryMethod::VirtualKeyboard))
    }

    /// Capture the current focus token. For an IME-aware text input this
    /// includes an activation generation, so moving to another text input
    /// changes the token; otherwise it is [`FocusToken::unfocused`].
    pub fn focus_token(&mut self) -> Result<FocusToken, InputError> {
        match self.input_method.as_mut() {
            Some(input_method) => input_method.focus_token(),
            None => Ok(FocusToken::unfocused()),
        }
    }

    /// Deliver text only if focus still matches `token` (captured at session
    /// start). If focus moved, returns [`InputError::FocusChanged`] instead of
    /// typing into a different window. When the original focus was not an
    /// IME-aware input, the virtual keyboard is used; focus changes between
    /// two non-IME clients cannot be detected by this protocol.
    pub fn commit_text_if_focused(
        &mut self,
        text: &str,
        token: &FocusToken,
        wait: Duration,
    ) -> Result<Option<DeliveryMethod>, InputError> {
        if text.is_empty() {
            return Ok(None);
        }

        let current = self.focus_token()?;
        if current != *token {
            return Err(InputError::FocusChanged);
        }

        if token.active {
            match self.commit_via_input_method(text, wait) {
                Ok(()) => Ok(Some(DeliveryMethod::InputMethod)),
                Err(InputError::NotActive { .. } | InputError::Unavailable) => {
                    Err(InputError::FocusChanged)
                }
                Err(error) => Err(error),
            }
        } else {
            self.commit_via_virtual_keyboard(text, Duration::from_millis(2))?;
            Ok(Some(DeliveryMethod::VirtualKeyboard))
        }
    }

    fn ensure_virtual_keyboard(&mut self) -> Result<&mut WaylandVirtualKeyboard, InputError> {
        if self.virtual_keyboard.is_none() {
            self.virtual_keyboard = Some(WaylandVirtualKeyboard::connect()?);
        }
        Ok(self
            .virtual_keyboard
            .as_mut()
            .expect("virtual keyboard was just connected"))
    }
}

impl TextSink for WaylandTextDelivery {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
        // At dictation time the user already focused the target. Give the
        // input method a short chance to activate, then fall back quickly.
        self.commit_text(text, Duration::from_millis(300))
            .map(|_| ())
            .map_err(|error| SinkError::failed(error.to_string()))
    }
}
