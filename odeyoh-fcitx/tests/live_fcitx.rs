//! Live Fcitx5 integration test (ignored by default).
//!
//! Requires a running headless session bus with fcitx5 and the odeyoh addon
//! loaded. `scripts/tests/fcitx-live.sh` sets that up.

use std::time::Duration;

use odeyoh_fcitx::{FcitxError, FcitxTextDelivery};
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::OwnedObjectPath;

const FCITX5: &str = "org.fcitx.Fcitx5";
const IM_PATH: &str = "/org/freedesktop/portal/inputmethod";
const IM_IFACE: &str = "org.fcitx.Fcitx.InputMethod1";
const IC_IFACE: &str = "org.fcitx.Fcitx.InputContext1";

const CAP_PREEDIT: u64 = 1 << 1;
const CAP_PASSWORD: u64 = 1 << 3;
const CAP_FORMATTED_PREEDIT: u64 = 1 << 4;
const CAP_SURROUNDING_TEXT: u64 = 1 << 6;
const CAP_PLAIN: u64 = CAP_PREEDIT | CAP_FORMATTED_PREEDIT | CAP_SURROUNDING_TEXT;

fn session_connection() -> Connection {
    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").expect("session bus address");
    zbus::blocking::connection::Builder::address(address.as_str())
        .unwrap()
        .build()
        .expect("connect to session bus")
}

fn call_context(connection: &Connection, context: &str, member: &str, capability: Option<u64>) {
    let result = match capability {
        Some(capability) => connection.call_method(
            Some(FCITX5),
            context,
            Some(IC_IFACE),
            member,
            &(capability,),
        ),
        None => connection.call_method(Some(FCITX5), context, Some(IC_IFACE), member, &()),
    };
    result.unwrap_or_else(|error| panic!("{member}: {error}"));
}

#[test]
#[ignore = "requires a running fcitx5 with the odeyoh addon"]
fn delivers_text_through_a_live_fcitx5_input_context() {
    let connection = session_connection();
    let reply = connection
        .call_method(
            Some(FCITX5),
            IM_PATH,
            Some(IM_IFACE),
            "CreateInputContext",
            &(vec![("program", "odeyoh-fcitx-live")],),
        )
        .expect("CreateInputContext");
    let (context, _uuid): (OwnedObjectPath, Vec<u8>) =
        reply.body().deserialize().expect("input context");
    let context = context.to_string();

    call_context(&connection, &context, "SetCapability", Some(CAP_PLAIN));
    call_context(&connection, &context, "FocusIn", None);

    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(IC_IFACE)
        .expect("interface")
        .member("CommitString")
        .expect("member")
        .build();
    let mut signals =
        MessageIterator::for_match_rule(rule, &connection, Some(8)).expect("watch CommitString");
    let waiter = std::thread::spawn(move || signals.next());

    let mut delivery = FcitxTextDelivery::bind().expect("bind fcitx addon socket");
    delivery
        .wait_for_addon(Duration::from_secs(5))
        .expect("fcitx5 addon connects");
    delivery
        .deliver_text("hola desde fcitx5")
        .expect("deliver through fcitx5");

    let message = waiter
        .join()
        .expect("waiter thread")
        .expect("signal stream ended")
        .expect("valid signal");
    let text: String = message.body().deserialize().expect("CommitString text");
    assert_eq!(text, "hola desde fcitx5");

    // Password fields are refused by the addon.
    call_context(
        &connection,
        &context,
        "SetCapability",
        Some(CAP_PLAIN | CAP_PASSWORD),
    );
    let error = delivery
        .deliver_text("secret")
        .expect_err("password field must refuse delivery");
    assert!(matches!(error, FcitxError::SecureField), "{error}");

    // Leaving the password field restores normal delivery.
    call_context(&connection, &context, "SetCapability", Some(CAP_PLAIN));
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(IC_IFACE)
        .expect("interface")
        .member("CommitString")
        .expect("member")
        .build();
    let mut signals =
        MessageIterator::for_match_rule(rule, &connection, Some(8)).expect("watch CommitString");
    let waiter = std::thread::spawn(move || signals.next());
    delivery
        .deliver_text("segunda entrega")
        .expect("second delivery");
    let message = waiter
        .join()
        .expect("waiter thread")
        .expect("signal stream ended")
        .expect("valid signal");
    let text: String = message.body().deserialize().expect("CommitString text");
    assert_eq!(text, "segunda entrega");

    call_context(&connection, &context, "FocusOut", None);
    call_context(&connection, &context, "DestroyIC", None);
}
