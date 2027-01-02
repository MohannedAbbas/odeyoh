use std::collections::HashMap;

use odeyoh_core::{SinkError, TextSink};
use thiserror::Error;
use zbus::blocking::Proxy;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::keysym::keysyms_for_text;

const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REMOTE_DESKTOP_INTERFACE: &str = "org.freedesktop.portal.RemoteDesktop";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const SESSION_INTERFACE: &str = "org.freedesktop.portal.Session";
const DEVICE_KEYBOARD: u32 = 1;

/// Errors from the xdg-desktop-portal RemoteDesktop backend.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PortalError {
    #[error("xdg-desktop-portal RemoteDesktop is unavailable: {0}")]
    Unavailable(String),

    #[error("portal request failed or was cancelled (response code {0})")]
    Rejected(u32),

    #[error("portal protocol error: {0}")]
    Protocol(String),

    #[error("portal D-Bus error: {0}")]
    Dbus(String),

    #[error("unsupported character {0:?} for portal keyboard injection")]
    UnsupportedChar(char),
}

pub(crate) trait PortalBus {
    fn create_session(
        &mut self,
        handle_token: &str,
        session_handle_token: &str,
    ) -> Result<String, PortalError>;
    fn select_devices(&mut self, session: &str, handle_token: &str) -> Result<(), PortalError>;
    fn start(&mut self, session: &str, handle_token: &str) -> Result<(), PortalError>;
    fn notify_keysym(
        &mut self,
        session: &str,
        keysym: u32,
        pressed: bool,
    ) -> Result<(), PortalError>;
    fn close_session(&mut self, session: &str) -> Result<(), PortalError>;
}

/// Text delivery through the `RemoteDesktop` portal by injecting keyboard
/// keysyms into an active portal session.
///
/// The first delivery creates a portal session (`CreateSession` →
/// `SelectDevices(keyboard)` → `Start`), which may show the desktop's remote
/// desktop permission dialog. Later deliveries reuse that session until it
/// fails or the delivery is dropped.
pub struct PortalTextDelivery {
    bus: Box<dyn PortalBus>,
    session: Option<String>,
    token_counter: u64,
}

impl std::fmt::Debug for PortalTextDelivery {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PortalTextDelivery")
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

impl PortalTextDelivery {
    /// Connect to the session bus and prepare portal delivery.
    pub fn connect() -> Result<Self, PortalError> {
        let bus = ZbusPortalBus::connect()?;
        Ok(Self::with_bus(Box::new(bus)))
    }

    pub(crate) fn with_bus(bus: Box<dyn PortalBus>) -> Self {
        Self {
            bus,
            session: None,
            token_counter: 0,
        }
    }

    /// Inject `text` into the focused application through RemoteDesktop.
    pub fn deliver_text(&mut self, text: &str) -> Result<(), PortalError> {
        if text.is_empty() {
            return Ok(());
        }
        let keysyms = keysyms_for_text(text)?;
        let session = self.ensure_session()?;

        for keysym in keysyms {
            let result = self
                .bus
                .notify_keysym(&session, keysym, true)
                .and_then(|()| self.bus.notify_keysym(&session, keysym, false));
            if let Err(error) = result {
                self.session = None;
                let _ = self.bus.close_session(&session);
                return Err(error);
            }
        }
        Ok(())
    }

    fn ensure_session(&mut self) -> Result<String, PortalError> {
        if let Some(session) = &self.session {
            return Ok(session.clone());
        }

        let create_handle = self.next_token("create");
        let session_token = self.next_token("session");
        let session = self.bus.create_session(&create_handle, &session_token)?;

        let select_handle = self.next_token("select");
        if let Err(error) = self.bus.select_devices(&session, &select_handle) {
            let _ = self.bus.close_session(&session);
            return Err(error);
        }

        let start_handle = self.next_token("start");
        if let Err(error) = self.bus.start(&session, &start_handle) {
            let _ = self.bus.close_session(&session);
            return Err(error);
        }

        self.session = Some(session.clone());
        Ok(session)
    }

    fn next_token(&mut self, prefix: &str) -> String {
        self.token_counter += 1;
        format!("odeyoh_{prefix}_{}", self.token_counter)
    }
}

impl Drop for PortalTextDelivery {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            let _ = self.bus.close_session(&session);
        }
    }
}

impl TextSink for PortalTextDelivery {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
        self.deliver_text(text)
            .map_err(|error| SinkError::failed(error.to_string()))
    }
}

struct ZbusPortalBus {
    connection: zbus::blocking::Connection,
}

impl ZbusPortalBus {
    fn connect() -> Result<Self, PortalError> {
        let connection = zbus::blocking::Connection::session().map_err(|error| {
            PortalError::Unavailable(format!("cannot connect to the session bus: {error}"))
        })?;
        Ok(Self { connection })
    }

    fn request_path(&self, token: &str) -> String {
        let sender = self
            .connection
            .unique_name()
            .map(|name| name.as_str().trim_start_matches(':').replace('.', "_"))
            .unwrap_or_else(|| format!("odeyoh_{}", std::process::id()));
        format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
    }

    fn call_request(
        &self,
        handle_token: &str,
        invoke: impl FnOnce(&zbus::blocking::Connection) -> Result<zbus::Message, zbus::Error>,
    ) -> Result<HashMap<String, OwnedValue>, PortalError> {
        let request_path = self.request_path(handle_token);
        let proxy = Proxy::new(
            &self.connection,
            PORTAL_SERVICE,
            request_path.as_str(),
            REQUEST_INTERFACE,
        )
        .map_err(|error| map_dbus("create portal Request proxy", error))?;
        let mut responses = proxy
            .receive_signal("Response")
            .map_err(|error| map_dbus("subscribe to portal Response", error))?;

        let reply =
            invoke(&self.connection).map_err(|error| map_dbus("portal method call", error))?;
        let returned: OwnedObjectPath = reply.body().deserialize().map_err(|error| {
            PortalError::Protocol(format!("portal request handle reply: {error}"))
        })?;
        if returned.as_str() != request_path {
            return Err(PortalError::Protocol(format!(
                "portal returned request handle {returned}, expected {request_path}"
            )));
        }

        let signal = responses
            .next()
            .ok_or_else(|| PortalError::Protocol("portal Response stream ended".to_owned()))?;
        let (response, results): (u32, HashMap<String, OwnedValue>) =
            signal
                .body()
                .deserialize()
                .map_err(|error| PortalError::Protocol(format!("portal Response body: {error}")))?;
        if response != 0 {
            return Err(PortalError::Rejected(response));
        }
        Ok(results)
    }

    fn session_path(session: &str) -> Result<OwnedObjectPath, PortalError> {
        OwnedObjectPath::try_from(session.to_owned()).map_err(|error| {
            PortalError::Protocol(format!(
                "invalid portal session handle `{session}`: {error}"
            ))
        })
    }
}

impl PortalBus for ZbusPortalBus {
    fn create_session(
        &mut self,
        handle_token: &str,
        session_handle_token: &str,
    ) -> Result<String, PortalError> {
        let mut options: HashMap<String, Value<'static>> = HashMap::new();
        options.insert(
            "handle_token".to_owned(),
            Value::from(handle_token.to_owned()),
        );
        options.insert(
            "session_handle_token".to_owned(),
            Value::from(session_handle_token.to_owned()),
        );
        let results = self.call_request(handle_token, |connection| {
            connection.call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some(REMOTE_DESKTOP_INTERFACE),
                "CreateSession",
                &(options,),
            )
        })?;

        let value = results.get("session_handle").ok_or_else(|| {
            PortalError::Protocol("CreateSession response missing session_handle".to_owned())
        })?;
        value_as_string(value).ok_or_else(|| {
            PortalError::Protocol("CreateSession session_handle is not a string".to_owned())
        })
    }

    fn select_devices(&mut self, session: &str, handle_token: &str) -> Result<(), PortalError> {
        let session_path = Self::session_path(session)?;
        let mut options: HashMap<String, Value<'static>> = HashMap::new();
        options.insert(
            "handle_token".to_owned(),
            Value::from(handle_token.to_owned()),
        );
        options.insert("types".to_owned(), Value::from(DEVICE_KEYBOARD));
        self.call_request(handle_token, |connection| {
            connection.call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some(REMOTE_DESKTOP_INTERFACE),
                "SelectDevices",
                &(session_path, options),
            )
        })?;
        Ok(())
    }

    fn start(&mut self, session: &str, handle_token: &str) -> Result<(), PortalError> {
        let session_path = Self::session_path(session)?;
        let mut options: HashMap<String, Value<'static>> = HashMap::new();
        options.insert(
            "handle_token".to_owned(),
            Value::from(handle_token.to_owned()),
        );
        self.call_request(handle_token, |connection| {
            connection.call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some(REMOTE_DESKTOP_INTERFACE),
                "Start",
                &(session_path, "", options),
            )
        })?;
        Ok(())
    }

    fn notify_keysym(
        &mut self,
        session: &str,
        keysym: u32,
        pressed: bool,
    ) -> Result<(), PortalError> {
        let session_path = Self::session_path(session)?;
        let keysym = i32::try_from(keysym).map_err(|_| {
            PortalError::Protocol(format!("keysym {keysym} does not fit the portal's int32"))
        })?;
        let state = u32::from(pressed);
        let options: HashMap<String, Value<'static>> = HashMap::new();
        self.connection
            .call_method(
                Some(PORTAL_SERVICE),
                PORTAL_PATH,
                Some(REMOTE_DESKTOP_INTERFACE),
                "NotifyKeyboardKeysym",
                &(session_path, options, keysym, state),
            )
            .map(|_| ())
            .map_err(|error| map_dbus("NotifyKeyboardKeysym", error))
    }

    fn close_session(&mut self, session: &str) -> Result<(), PortalError> {
        let session_path = Self::session_path(session)?;
        self.connection
            .call_method(
                Some(PORTAL_SERVICE),
                session_path.as_str(),
                Some(SESSION_INTERFACE),
                "Close",
                &(),
            )
            .map(|_| ())
            .map_err(|error| map_dbus("close portal session", error))
    }
}

fn map_dbus(context: &str, error: zbus::Error) -> PortalError {
    let message = format!("{context}: {error}");
    if matches!(error, zbus::Error::InputOutput(_))
        || message.contains("ServiceUnknown")
        || message.contains("NameHasNoOwner")
        || message.contains("org.freedesktop.portal.Desktop")
    {
        PortalError::Unavailable(message)
    } else {
        PortalError::Dbus(message)
    }
}

fn value_as_string(value: &Value<'_>) -> Option<String> {
    match value {
        Value::Str(text) => Some(text.as_str().to_owned()),
        Value::ObjectPath(path) => Some(path.as_str().to_owned()),
        Value::Value(inner) => value_as_string(inner),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use odeyoh_core::TextSink;

    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Call {
        Create {
            handle: String,
            session_token: String,
        },
        Select {
            session: String,
            handle: String,
        },
        Start {
            session: String,
            handle: String,
        },
        Notify {
            session: String,
            keysym: u32,
            pressed: bool,
        },
        Close {
            session: String,
        },
    }

    #[derive(Debug, Default)]
    struct FakeState {
        calls: Vec<Call>,
        session: String,
        fail_create: Option<PortalError>,
        fail_select: Option<PortalError>,
        fail_start: Option<PortalError>,
        fail_notify_at: Option<usize>,
        notify_count: usize,
    }

    struct FakeBus {
        state: Rc<RefCell<FakeState>>,
    }

    impl PortalBus for FakeBus {
        fn create_session(
            &mut self,
            handle_token: &str,
            session_handle_token: &str,
        ) -> Result<String, PortalError> {
            let mut state = self.state.borrow_mut();
            state.calls.push(Call::Create {
                handle: handle_token.to_owned(),
                session_token: session_handle_token.to_owned(),
            });
            if let Some(error) = state.fail_create.clone() {
                return Err(error);
            }
            Ok(state.session.clone())
        }

        fn select_devices(&mut self, session: &str, handle_token: &str) -> Result<(), PortalError> {
            let mut state = self.state.borrow_mut();
            state.calls.push(Call::Select {
                session: session.to_owned(),
                handle: handle_token.to_owned(),
            });
            match state.fail_select.clone() {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }

        fn start(&mut self, session: &str, handle_token: &str) -> Result<(), PortalError> {
            let mut state = self.state.borrow_mut();
            state.calls.push(Call::Start {
                session: session.to_owned(),
                handle: handle_token.to_owned(),
            });
            match state.fail_start.clone() {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }

        fn notify_keysym(
            &mut self,
            session: &str,
            keysym: u32,
            pressed: bool,
        ) -> Result<(), PortalError> {
            let mut state = self.state.borrow_mut();
            let index = state.notify_count;
            state.notify_count += 1;
            state.calls.push(Call::Notify {
                session: session.to_owned(),
                keysym,
                pressed,
            });
            if state.fail_notify_at == Some(index) {
                return Err(PortalError::Dbus("injected failure".to_owned()));
            }
            Ok(())
        }

        fn close_session(&mut self, session: &str) -> Result<(), PortalError> {
            let mut state = self.state.borrow_mut();
            state.calls.push(Call::Close {
                session: session.to_owned(),
            });
            Ok(())
        }
    }

    const SESSION: &str = "/org/freedesktop/portal/desktop/session/1_1/odeyoh";

    fn delivery(state: Rc<RefCell<FakeState>>) -> PortalTextDelivery {
        PortalTextDelivery::with_bus(Box::new(FakeBus { state }))
    }

    fn fake_state() -> Rc<RefCell<FakeState>> {
        Rc::new(RefCell::new(FakeState {
            session: SESSION.to_owned(),
            ..FakeState::default()
        }))
    }

    fn calls(state: &Rc<RefCell<FakeState>>) -> Vec<Call> {
        state.borrow().calls.clone()
    }

    fn notify_calls(state: &Rc<RefCell<FakeState>>) -> Vec<(u32, bool)> {
        calls(state)
            .into_iter()
            .filter_map(|call| match call {
                Call::Notify {
                    keysym, pressed, ..
                } => Some((keysym, pressed)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn deliver_creates_session_selects_keyboard_starts_and_types_keysyms() {
        let state = fake_state();
        let mut delivery = delivery(Rc::clone(&state));

        delivery.deliver_text("hola\nñ").unwrap();

        let recorded = calls(&state);
        assert!(matches!(
            &recorded[0],
            Call::Create { handle, session_token } if !handle.is_empty() && !session_token.is_empty()
        ));
        assert!(matches!(
            &recorded[1],
            Call::Select { session, .. } if session == SESSION
        ));
        assert!(matches!(
            &recorded[2],
            Call::Start { session, .. } if session == SESSION
        ));
        assert_eq!(
            notify_calls(&state),
            vec![
                (0x68, true),
                (0x68, false),
                (0x6f, true),
                (0x6f, false),
                (0x6c, true),
                (0x6c, false),
                (0x61, true),
                (0x61, false),
                (0xff0d, true),
                (0xff0d, false),
                (0x00f1, true),
                (0x00f1, false),
            ]
        );
    }

    #[test]
    fn reuses_session_across_deliveries() {
        let state = fake_state();
        let mut delivery = delivery(Rc::clone(&state));
        delivery.deliver_text("one").unwrap();
        state.borrow_mut().calls.clear();

        delivery.deliver_text("two").unwrap();

        let recorded = calls(&state);
        assert!(
            recorded
                .iter()
                .all(|call| matches!(call, Call::Notify { .. })),
            "{recorded:?}"
        );
        assert_eq!(notify_calls(&state).len(), 6);
    }

    #[test]
    fn create_failure_is_reported_and_retried() {
        let state = fake_state();
        state.borrow_mut().fail_create = Some(PortalError::Rejected(1));
        let mut delivery = delivery(Rc::clone(&state));

        assert_eq!(
            delivery.deliver_text("hola").unwrap_err(),
            PortalError::Rejected(1)
        );
        assert!(matches!(calls(&state).as_slice(), [Call::Create { .. }]));

        state.borrow_mut().fail_create = None;
        state.borrow_mut().calls.clear();
        delivery.deliver_text("hola").unwrap();
        assert!(matches!(calls(&state).first(), Some(Call::Create { .. })));
    }

    #[test]
    fn select_failure_closes_the_session_and_retries_next_time() {
        let state = fake_state();
        state.borrow_mut().fail_select = Some(PortalError::Rejected(2));
        let mut delivery = delivery(Rc::clone(&state));

        assert_eq!(
            delivery.deliver_text("hola").unwrap_err(),
            PortalError::Rejected(2)
        );
        let recorded = calls(&state);
        assert!(matches!(&recorded[0], Call::Create { .. }));
        assert!(matches!(&recorded[1], Call::Select { .. }));
        assert_eq!(
            recorded.last(),
            Some(&Call::Close {
                session: SESSION.to_owned()
            })
        );

        state.borrow_mut().fail_select = None;
        state.borrow_mut().calls.clear();
        delivery.deliver_text("hola").unwrap();
        assert!(matches!(calls(&state)[0], Call::Create { .. }));
    }

    #[test]
    fn start_failure_closes_the_session_and_retries_next_time() {
        let state = fake_state();
        state.borrow_mut().fail_start = Some(PortalError::Rejected(1));
        let mut delivery = delivery(Rc::clone(&state));

        assert_eq!(
            delivery.deliver_text("hola").unwrap_err(),
            PortalError::Rejected(1)
        );
        assert!(matches!(
            calls(&state).last(),
            Some(Call::Close { session }) if session == SESSION
        ));

        state.borrow_mut().fail_start = None;
        state.borrow_mut().calls.clear();
        delivery.deliver_text("hola").unwrap();
        assert!(matches!(calls(&state)[0], Call::Create { .. }));
    }

    #[test]
    fn notify_failure_clears_and_closes_the_session() {
        let state = fake_state();
        state.borrow_mut().fail_notify_at = Some(3);
        let mut delivery = delivery(Rc::clone(&state));

        let error = delivery.deliver_text("hola").unwrap_err();
        assert!(matches!(error, PortalError::Dbus(_)));
        assert!(matches!(
            calls(&state).last(),
            Some(Call::Close { session }) if session == SESSION
        ));

        state.borrow_mut().fail_notify_at = None;
        state.borrow_mut().calls.clear();
        delivery.deliver_text("hola").unwrap();
        assert!(matches!(calls(&state)[0], Call::Create { .. }));
    }

    #[test]
    fn unsupported_character_fails_before_touching_the_bus() {
        let state = fake_state();
        let mut delivery = delivery(Rc::clone(&state));

        assert_eq!(
            delivery.deliver_text("ok\u{7}no").unwrap_err(),
            PortalError::UnsupportedChar('\u{7}')
        );
        assert!(calls(&state).is_empty());
    }

    #[test]
    fn empty_text_is_a_noop() {
        let state = fake_state();
        let mut delivery = delivery(Rc::clone(&state));
        delivery.deliver_text("").unwrap();
        assert!(calls(&state).is_empty());
    }

    #[test]
    fn drop_closes_an_active_session() {
        let state = fake_state();
        {
            let mut delivery = delivery(Rc::clone(&state));
            delivery.deliver_text("hola").unwrap();
        }
        assert_eq!(
            calls(&state).last(),
            Some(&Call::Close {
                session: SESSION.to_owned()
            })
        );
    }

    #[test]
    fn text_sink_adapter_maps_errors() {
        let state = fake_state();
        state.borrow_mut().fail_create = Some(PortalError::Rejected(1));
        let mut delivery = delivery(Rc::clone(&state));
        let error = TextSink::deliver(&mut delivery, "hola").unwrap_err();
        assert!(error.to_string().contains("portal"), "{error}");
    }

    #[test]
    fn portal_result_values_are_unwrapped_and_classified() {
        let string = Value::from("hello".to_owned());
        assert_eq!(value_as_string(&string).as_deref(), Some("hello"));
        assert_eq!(
            value_as_string(&Value::Value(Box::new(string))).as_deref(),
            Some("hello")
        );
        let path = OwnedObjectPath::try_from("/org/freedesktop/portal/desktop")
            .unwrap()
            .into_inner();
        assert_eq!(
            value_as_string(&Value::ObjectPath(path)).as_deref(),
            Some("/org/freedesktop/portal/desktop")
        );
        assert_eq!(value_as_string(&Value::U32(1)), None);
    }

    #[test]
    fn dbus_errors_are_classified_and_invalid_session_handles_rejected() {
        let missing = map_dbus(
            "CreateSession",
            zbus::Error::Failure("org.freedesktop.DBus.Error.ServiceUnknown".to_owned()),
        );
        assert!(matches!(missing, PortalError::Unavailable(_)));

        let other = map_dbus("Start", zbus::Error::Failure("denied".to_owned()));
        assert!(matches!(other, PortalError::Dbus(_)));

        let io = std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed");
        let gone = map_dbus("Start", zbus::Error::InputOutput(std::sync::Arc::new(io)));
        assert!(matches!(gone, PortalError::Unavailable(_)));

        let bad =
            ZbusPortalBus::session_path("not/a/path").expect_err("invalid session path must fail");
        assert!(matches!(bad, PortalError::Protocol(_)));
    }
}
