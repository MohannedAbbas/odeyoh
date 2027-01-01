//! Live IBus protocol test (ignored by default).
//!
//! Run inside an isolated session with `ibus-daemon` running:
//!
//! ```sh
//! IBUS_ADDRESS="$(..." cargo test -p odeyoh-ibus --test live_ibus -- --ignored --nocapture
//! ```
//!
//! See `scripts/tests/ibus-live.sh` for the isolated harness.

use odeyoh_ibus::IbusTextDelivery;
use zbus::Address;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const IBUS_SERVICE: &str = "org.freedesktop.IBus";
const IBUS_PATH: &str = "/org/freedesktop/IBus";
const IBUS_INTERFACE: &str = "org.freedesktop.IBus";
const CONTEXT_INTERFACE: &str = "org.freedesktop.IBus.InputContext";
const CAP_FOCUS: u32 = 1 << 3;

fn engine_name(value: &Value<'_>) -> Option<String> {
    let value = match value {
        Value::Value(inner) => inner.as_ref(),
        other => other,
    };
    let Value::Structure(structure) = value else {
        return None;
    };
    match structure.fields().get(2) {
        Some(Value::Str(name)) => Some(name.to_string()),
        _ => None,
    }
}

fn global_engine(connection: &Connection) -> Option<String> {
    let reply = connection
        .call_method(
            Some(IBUS_SERVICE),
            IBUS_PATH,
            Some(IBUS_INTERFACE),
            "GetGlobalEngine",
            &(),
        )
        .ok()?;
    let value: OwnedValue = reply.body().deserialize().ok()?;
    engine_name(&value)
}

#[test]
#[ignore = "requires a running ibus-daemon (set IBUS_ADDRESS)"]
fn delivers_text_through_a_live_ibus_input_context() {
    let raw_address = std::env::var("IBUS_ADDRESS").expect("IBUS_ADDRESS must be set");
    let address = Address::try_from(raw_address.as_str()).expect("valid IBUS_ADDRESS");

    let client = zbus::blocking::connection::Builder::address(address.clone())
        .expect("address builder")
        .build()
        .expect("connect test client to IBus");

    let reply = client
        .call_method(
            Some(IBUS_SERVICE),
            IBUS_PATH,
            Some(IBUS_INTERFACE),
            "CreateInputContext",
            &("odeyoh-live-test",),
        )
        .expect("CreateInputContext");
    let context: OwnedObjectPath = reply.body().deserialize().expect("context object path");

    client
        .call_method(
            Some(IBUS_SERVICE),
            context.as_str(),
            Some(CONTEXT_INTERFACE),
            "SetCapabilities",
            &(CAP_FOCUS,),
        )
        .expect("SetCapabilities");
    client
        .call_method(
            Some(IBUS_SERVICE),
            context.as_str(),
            Some(CONTEXT_INTERFACE),
            "FocusIn",
            &(),
        )
        .expect("FocusIn");

    // A bare ibus-daemon has no panel/desktop shell to pick a default engine
    // when the context is focused, so install one explicitly; on GNOME/KDE a
    // user input method is already global.
    client
        .call_method(
            Some(IBUS_SERVICE),
            IBUS_PATH,
            Some(IBUS_INTERFACE),
            "SetGlobalEngine",
            &("xkb:us::eng",),
        )
        .expect("SetGlobalEngine default");
    let before = global_engine(&client);
    assert_eq!(before.as_deref(), Some("xkb:us::eng"));

    let mut delivery =
        IbusTextDelivery::connect_to(address.clone()).expect("connect odeyoh IBus delivery");

    for text in ["hola desde ibus", "segunda entrega"] {
        delivery
            .deliver_text(text)
            .expect("deliver text through IBus");

        // IBus 1.5.29 emits signals with a nonstandard sender header that
        // zbus cannot parse; query the restored engine on a fresh connection
        // so those signals are not in its incoming stream. CommitText receipt
        // is checked by `scripts/tests/ibus-live.sh` with dbus-monitor while
        // this test keeps the focused context alive.
        let observer = zbus::blocking::connection::Builder::address(address.clone())
            .expect("observer address builder")
            .build()
            .expect("connect observer to IBus");
        let after = global_engine(&observer);
        assert_eq!(after, before, "IBus global engine must be restored");
        drop(observer);
    }

    drop(client);
}
