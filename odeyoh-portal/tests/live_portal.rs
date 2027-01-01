//! Live portal protocol test against a mock RemoteDesktop portal service.
//!
//! Requires a session bus (`scripts/tests/portal-live.sh` provides one with
//! `dbus-run-session`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use odeyoh_portal::{PortalError, PortalTextDelivery};
use zbus::interface;
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";

#[derive(Debug, Clone, PartialEq, Eq)]
enum RecordedCall {
    Create {
        handle_token: String,
        session_token: String,
    },
    Select {
        session: String,
        types: u32,
    },
    Start {
        session: String,
        parent_window: String,
    },
    Notify {
        session: String,
        keysym: i32,
        state: u32,
    },
}

struct MockPortal {
    connection: zbus::blocking::Connection,
    calls: Arc<Mutex<Vec<RecordedCall>>>,
    fail_start: Arc<AtomicBool>,
}

fn value_as_string(value: &Value<'_>) -> Option<String> {
    match value {
        Value::Str(text) => Some(text.as_str().to_owned()),
        Value::ObjectPath(path) => Some(path.as_str().to_owned()),
        Value::Value(inner) => value_as_string(inner),
        _ => None,
    }
}

fn option_string(options: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    options.get(key).and_then(|value| value_as_string(value))
}

fn option_u32(options: &HashMap<String, OwnedValue>, key: &str) -> Option<u32> {
    let value = options.get(key)?;
    let mut value: &Value<'_> = value;
    loop {
        match value {
            Value::Value(inner) => value = inner,
            Value::U32(number) => return Some(*number),
            _ => return None,
        }
    }
}

impl MockPortal {
    fn sender_component(header: &Header<'_>) -> String {
        header
            .sender()
            .expect("portal call has a sender")
            .as_str()
            .trim_start_matches(':')
            .replace('.', "_")
    }

    fn request_path(header: &Header<'_>, options: &HashMap<String, OwnedValue>) -> String {
        let token = option_string(options, "handle_token")
            .unwrap_or_else(|| format!("mock_{}", std::process::id()));
        format!(
            "/org/freedesktop/portal/desktop/request/{}/{}",
            Self::sender_component(header),
            token
        )
    }

    fn respond(
        &self,
        header: &Header<'_>,
        options: &HashMap<String, OwnedValue>,
        code: u32,
        results: HashMap<String, Value<'static>>,
    ) -> OwnedObjectPath {
        let path = Self::request_path(header, options);
        let connection = self.connection.clone();
        let signal_path = path.clone();
        std::thread::spawn(move || {
            let _ = connection.emit_signal(
                None::<&str>,
                signal_path.as_str(),
                REQUEST_INTERFACE,
                "Response",
                &(code, results),
            );
        });
        OwnedObjectPath::try_from(path).expect("valid request path")
    }
}

#[interface(name = "org.freedesktop.portal.RemoteDesktop")]
impl MockPortal {
    fn create_session(
        &self,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        let handle_token = option_string(&options, "handle_token").expect("handle_token");
        let session_token =
            option_string(&options, "session_handle_token").expect("session_handle_token");
        let session_path = format!(
            "/org/freedesktop/portal/desktop/session/{}/{}",
            Self::sender_component(&header),
            session_token
        );
        self.calls.lock().unwrap().push(RecordedCall::Create {
            handle_token,
            session_token,
        });
        let mut results = HashMap::new();
        results.insert("session_handle".to_owned(), Value::from(session_path));
        self.respond(&header, &options, 0, results)
    }

    fn select_devices(
        &self,
        session: OwnedObjectPath,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        let types = option_u32(&options, "types").unwrap_or(0);
        self.calls.lock().unwrap().push(RecordedCall::Select {
            session: session.to_string(),
            types,
        });
        self.respond(&header, &options, 0, HashMap::new())
    }

    fn start(
        &self,
        session: OwnedObjectPath,
        parent_window: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        self.calls.lock().unwrap().push(RecordedCall::Start {
            session: session.to_string(),
            parent_window,
        });
        let code = if self.fail_start.load(Ordering::SeqCst) {
            2
        } else {
            0
        };
        self.respond(&header, &options, code, HashMap::new())
    }

    fn notify_keyboard_keysym(
        &self,
        session: OwnedObjectPath,
        _options: HashMap<String, OwnedValue>,
        keysym: i32,
        state: u32,
    ) {
        self.calls.lock().unwrap().push(RecordedCall::Notify {
            session: session.to_string(),
            keysym,
            state,
        });
    }
}

#[test]
#[ignore = "requires a session bus (run via scripts/tests/portal-live.sh)"]
fn delivers_keysyms_through_a_mock_remote_desktop_portal() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let fail_start = Arc::new(AtomicBool::new(true));
    let server = zbus::blocking::connection::Builder::session()
        .expect("session bus")
        .name("org.freedesktop.portal.Desktop")
        .expect("request portal name")
        .build()
        .expect("build mock portal connection");
    server
        .object_server()
        .at(
            PORTAL_PATH,
            MockPortal {
                connection: server.clone(),
                calls: Arc::clone(&calls),
                fail_start: Arc::clone(&fail_start),
            },
        )
        .expect("serve mock portal");

    let mut delivery = PortalTextDelivery::connect().expect("connect portal delivery");
    assert_eq!(
        delivery.deliver_text("hola").unwrap_err(),
        PortalError::Rejected(2)
    );

    fail_start.store(false, Ordering::SeqCst);
    delivery.deliver_text("hola\nñ").expect("deliver first");
    delivery.deliver_text("é").expect("deliver second");

    let recorded = calls.lock().unwrap().clone();
    let creates: Vec<_> = recorded
        .iter()
        .filter_map(|call| match call {
            RecordedCall::Create {
                handle_token,
                session_token,
            } => Some((handle_token.clone(), session_token.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(creates.len(), 2, "failed start retries with a new session");
    for (handle, session) in &creates {
        assert!(!handle.is_empty());
        assert!(!session.is_empty());
    }

    let selects: Vec<u32> = recorded
        .iter()
        .filter_map(|call| match call {
            RecordedCall::Select { types, .. } => Some(*types),
            _ => None,
        })
        .collect();
    assert_eq!(selects, vec![1, 1]);

    let starts = recorded
        .iter()
        .filter(|call| matches!(call, RecordedCall::Start { .. }))
        .count();
    assert_eq!(starts, 2);

    let notifications: Vec<(i32, u32)> = recorded
        .iter()
        .filter_map(|call| match call {
            RecordedCall::Notify { keysym, state, .. } => Some((*keysym, *state)),
            _ => None,
        })
        .collect();
    let mut expected = Vec::new();
    for keysym in [0x68, 0x6f, 0x6c, 0x61, 0xff0d, 0xf1, 0xe9] {
        expected.push((keysym, 1));
        expected.push((keysym, 0));
    }
    assert_eq!(notifications, expected);
}
