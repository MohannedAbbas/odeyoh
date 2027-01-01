use std::sync::{Arc, Mutex};

use zbus::interface;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::protocol::{ENGINE_INTERFACE, ENGINE_PATH, FACTORY_INTERFACE};

/// Focus/content-type state exposed by the IBus engine callbacks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EngineState {
    focused: bool,
    content_purpose: u32,
    content_hints: u32,
}

#[cfg(test)]
impl EngineState {
    pub(crate) fn with_focus(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub(crate) fn with_content_type(mut self, (purpose, hints): (u32, u32)) -> Self {
        self.content_purpose = purpose;
        self.content_hints = hints;
        self
    }

    pub(crate) fn is_focused(&self) -> bool {
        self.focused
    }

    /// Password (8) and PIN (9) are hidden input fields; refuse dictation there.
    pub(crate) fn is_secure(&self) -> bool {
        matches!(self.content_purpose, 8 | 9)
    }
}

pub(crate) struct EngineObject {
    state: Arc<Mutex<EngineState>>,
}

impl EngineObject {
    pub(crate) fn new(state: Arc<Mutex<EngineState>>) -> Self {
        Self { state }
    }

    fn set_focused(&self, focused: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.focused = focused;
    }

    fn update_content_type(&self, purpose: u32, hints: u32) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.content_purpose = purpose;
        state.content_hints = hints;
    }
}

#[interface(name = "org.freedesktop.IBus.Engine", spawn = false)]
#[allow(clippy::unused_self)]
impl EngineObject {
    fn focus_in(&self) {
        self.set_focused(true);
    }

    fn focus_in_id(&self, _object_path: String, _client: String) {
        self.set_focused(true);
    }

    fn focus_out(&self) {
        self.set_focused(false);
    }

    fn focus_out_id(&self, _object_path: String) {
        self.set_focused(false);
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn focus_id(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn active_surrounding_text(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn set_content_type(&self, value: (u32, u32)) {
        self.update_content_type(value.0, value.1);
    }

    fn process_key_event(&self, _keyval: u32, _keycode: u32, _state: u32) -> bool {
        false
    }

    fn set_capabilities(&self, _caps: u32) {}

    fn set_cursor_location(&self, _x: i32, _y: i32, _w: i32, _h: i32) {}

    fn property_activate(&self, _name: String, _state: u32) {}

    fn enable(&self) {}

    fn disable(&self) {}

    fn reset(&self) {}

    fn page_up(&self) {}

    fn page_down(&self) {}

    fn cursor_up(&self) {}

    fn cursor_down(&self) {}

    fn candidate_clicked(&self, _index: u32, _button: u32, _state: u32) {}

    fn set_surrounding_text(&self, _text: OwnedValue, _cursor_pos: u32, _anchor_pos: u32) {}
}

pub(crate) struct FactoryObject;

#[interface(name = "org.freedesktop.IBus.Factory")]
impl FactoryObject {
    fn create_engine(&self, _name: String) -> OwnedObjectPath {
        OwnedObjectPath::try_from(ENGINE_PATH).expect("static engine object path is valid")
    }
}

// Keep the D-Bus interface names visible to the compiler/linters even though
// zbus generates the actual interface metadata from the macro attributes.
const _: () = {
    let _ = ENGINE_INTERFACE;
    let _ = FACTORY_INTERFACE;
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_updates_the_engine_state() {
        let state = EngineState::default();
        assert!(!state.is_focused());

        let state = state.with_focus(true);
        assert!(state.is_focused());

        let state = state.with_focus(false);
        assert!(!state.is_focused());
    }

    #[test]
    fn password_and_pin_content_types_are_secure() {
        let free_form = EngineState::default().with_content_type((0, 0));
        assert!(!free_form.is_secure());

        let password = EngineState::default().with_content_type((8, 0));
        assert!(password.is_secure());

        let pin = EngineState::default().with_content_type((9, 0));
        assert!(pin.is_secure());

        let email = EngineState::default().with_content_type((6, 0));
        assert!(!email.is_secure());
    }
}
