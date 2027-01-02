use std::sync::{Arc, Mutex};

use odeyoh_core::{SinkError, TextSink};
use thiserror::Error;
use zbus::Address;
use zbus::blocking::connection::{self, Connection};
use zbus::zvariant::{OwnedValue, Value};

use crate::address::discover_address;
use crate::protocol::{
    ENGINE_INTERFACE, ENGINE_NAME, ENGINE_PATH, FACTORY_PATH, IBUS_INTERFACE, IBUS_PATH,
    IBUS_SERVICE, component_value, global_engine_name, ibus_text_value,
};
use crate::service::{EngineObject, EngineState, FactoryObject};

/// Errors from the IBus text-delivery backend.
#[derive(Debug, Error)]
pub enum IbusError {
    #[error("IBus is unavailable: {0}")]
    Unavailable(String),

    #[error("IBus request failed: {0}")]
    Backend(String),
}

impl IbusError {
    pub(crate) fn unavailable(message: impl Into<String>) -> Self {
        Self::Unavailable(message.into())
    }

    pub(crate) fn backend(message: impl Into<String>) -> Self {
        Self::Backend(message.into())
    }
}

/// Minimal IBus bus operations used by [`IbusTextDelivery`].
///
/// The production implementation talks to the IBus private bus over D-Bus;
/// tests substitute a scripted fake.
pub(crate) trait IbusBus {
    fn register_component(&mut self) -> Result<(), IbusError>;
    fn global_engine(&mut self) -> Result<Option<String>, IbusError>;
    fn set_global_engine(&mut self, name: &str) -> Result<(), IbusError>;
    fn commit_text(&mut self, text: &str) -> Result<(), IbusError>;
}

/// IBus text delivery: registers `odeyoh` as an IBus engine, makes it the
/// global engine for one commit, emits `CommitText`, and restores the user's
/// previous engine.
pub struct IbusTextDelivery {
    bus: Box<dyn IbusBus>,
    last_user_engine: Option<String>,
}

impl IbusTextDelivery {
    /// Connect to the session's IBus private bus and register the engine.
    pub fn connect() -> Result<Self, IbusError> {
        let address = discover_address()?;
        Self::connect_to(address)
    }

    /// Connect to a specific IBus private-bus address.
    pub fn connect_to(address: Address) -> Result<Self, IbusError> {
        let state = Arc::new(Mutex::new(EngineState::default()));
        let connection = connection::Builder::address(address)
            .map_err(|error| IbusError::unavailable(format!("invalid IBus address: {error}")))?
            .serve_at(FACTORY_PATH, FactoryObject)
            .map_err(|error| {
                IbusError::unavailable(format!("cannot serve the IBus factory object: {error}"))
            })?
            .serve_at(ENGINE_PATH, EngineObject::new(state))
            .map_err(|error| {
                IbusError::unavailable(format!("cannot serve the IBus engine object: {error}"))
            })?
            .build()
            .map_err(|error| IbusError::unavailable(format!("cannot connect to IBus: {error}")))?;

        Self::new(Box::new(ZbusBus { connection }))
    }

    pub(crate) fn new(mut bus: Box<dyn IbusBus>) -> Result<Self, IbusError> {
        bus.register_component()?;
        Ok(Self {
            bus,
            last_user_engine: None,
        })
    }

    /// Deliver `text` into the currently focused IBus input context.
    pub fn deliver_text(&mut self, text: &str) -> Result<(), IbusError> {
        if text.is_empty() {
            return Ok(());
        }

        let current = self.bus.global_engine()?;
        if let Some(name) = current
            .as_deref()
            .filter(|name| !name.is_empty() && *name != ENGINE_NAME)
        {
            self.last_user_engine = Some(name.to_owned());
        }

        if current.as_deref() == Some(ENGINE_NAME) {
            return self.bus.commit_text(text);
        }

        self.bus.set_global_engine(ENGINE_NAME)?;
        let commit_result = self.bus.commit_text(text);
        let restore_result = match self.last_user_engine.clone() {
            Some(previous) => self.bus.set_global_engine(&previous),
            None => Ok(()),
        };

        match (commit_result, restore_result) {
            (Err(error), _) => Err(error),
            (Ok(()), Err(error)) => Err(error),
            (Ok(()), Ok(())) => Ok(()),
        }
    }
}

impl TextSink for IbusTextDelivery {
    fn deliver(&mut self, text: &str) -> Result<(), SinkError> {
        self.deliver_text(text)
            .map_err(|error| SinkError::failed(error.to_string()))
    }
}

fn map_bus_error(member: &str, error: zbus::Error) -> IbusError {
    match error {
        zbus::Error::InputOutput(_) => {
            IbusError::Unavailable(format!("{member} failed: {error} (IBus connection lost)"))
        }
        other => IbusError::backend(format!("{member} failed: {other}")),
    }
}

struct ZbusBus {
    connection: Connection,
}

impl IbusBus for ZbusBus {
    fn register_component(&mut self) -> Result<(), IbusError> {
        self.connection
            .call_method(
                Some(IBUS_SERVICE),
                IBUS_PATH,
                Some(IBUS_INTERFACE),
                "RegisterComponent",
                &(component_value(),),
            )
            .map(|_| ())
            .map_err(|error| map_bus_error("RegisterComponent", error))
    }

    fn global_engine(&mut self) -> Result<Option<String>, IbusError> {
        let reply = match self.connection.call_method(
            Some(IBUS_SERVICE),
            IBUS_PATH,
            Some(IBUS_INTERFACE),
            "GetGlobalEngine",
            &(),
        ) {
            Ok(reply) => reply,
            Err(zbus::Error::MethodError(_, detail, _))
                if detail
                    .as_deref()
                    .is_some_and(|message| message.contains("No global engine")) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(map_bus_error("GetGlobalEngine", error)),
        };

        let value: OwnedValue = reply
            .body()
            .deserialize()
            .map_err(|error| IbusError::backend(format!("GetGlobalEngine reply: {error}")))?;
        Ok(global_engine_name(&Value::from(value)))
    }

    fn set_global_engine(&mut self, name: &str) -> Result<(), IbusError> {
        self.connection
            .call_method(
                Some(IBUS_SERVICE),
                IBUS_PATH,
                Some(IBUS_INTERFACE),
                "SetGlobalEngine",
                &(name,),
            )
            .map(|_| ())
            .map_err(|error| map_bus_error("SetGlobalEngine", error))
    }

    fn commit_text(&mut self, text: &str) -> Result<(), IbusError> {
        self.connection
            .emit_signal(
                None::<&str>,
                ENGINE_PATH,
                ENGINE_INTERFACE,
                "CommitText",
                &(ibus_text_value(text),),
            )
            .map_err(|error| map_bus_error("CommitText", error))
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
        Register,
        GetGlobal,
        SetGlobal(String),
        Commit(String),
    }

    #[derive(Debug, Default)]
    struct FakeState {
        calls: Vec<Call>,
        global_engine: Option<String>,
        register_error: Option<String>,
        get_error: Option<String>,
        set_error: Option<String>,
        commit_error: Option<String>,
    }

    struct FakeBus {
        state: Rc<RefCell<FakeState>>,
    }

    impl FakeBus {
        fn new(state: Rc<RefCell<FakeState>>) -> Self {
            Self { state }
        }
    }

    impl IbusBus for FakeBus {
        fn register_component(&mut self) -> Result<(), IbusError> {
            let mut state = self.state.borrow_mut();
            state.calls.push(Call::Register);
            match state.register_error.clone() {
                Some(error) => Err(IbusError::Backend(error)),
                None => Ok(()),
            }
        }

        fn global_engine(&mut self) -> Result<Option<String>, IbusError> {
            let mut state = self.state.borrow_mut();
            state.calls.push(Call::GetGlobal);
            match state.get_error.clone() {
                Some(error) => Err(IbusError::Backend(error)),
                None => Ok(state.global_engine.clone()),
            }
        }

        fn set_global_engine(&mut self, name: &str) -> Result<(), IbusError> {
            let mut state = self.state.borrow_mut();
            state.calls.push(Call::SetGlobal(name.to_owned()));
            match state.set_error.clone() {
                Some(error) => Err(IbusError::Backend(error)),
                None => {
                    state.global_engine = Some(name.to_owned());
                    Ok(())
                }
            }
        }

        fn commit_text(&mut self, text: &str) -> Result<(), IbusError> {
            let mut state = self.state.borrow_mut();
            state.calls.push(Call::Commit(text.to_owned()));
            match state.commit_error.clone() {
                Some(error) => Err(IbusError::Backend(error)),
                None => Ok(()),
            }
        }
    }

    fn delivery(state: Rc<RefCell<FakeState>>) -> IbusTextDelivery {
        IbusTextDelivery::new(Box::new(FakeBus::new(state))).expect("fake bus connects")
    }

    fn calls(state: &Rc<RefCell<FakeState>>) -> Vec<Call> {
        state.borrow().calls.clone()
    }

    #[test]
    fn connect_registers_the_component() {
        let state = Rc::new(RefCell::new(FakeState::default()));
        let _delivery = delivery(Rc::clone(&state));
        assert_eq!(calls(&state), vec![Call::Register]);
    }

    #[test]
    fn connect_reports_registration_errors() {
        let state = Rc::new(RefCell::new(FakeState {
            register_error: Some("component rejected".to_owned()),
            ..FakeState::default()
        }));
        let error = IbusTextDelivery::new(Box::new(FakeBus::new(state)))
            .err()
            .unwrap();
        assert!(matches!(error, IbusError::Backend(_)));
        assert!(error.to_string().contains("component rejected"));
    }

    #[test]
    fn deliver_switches_commits_and_restores_the_previous_engine() {
        let state = Rc::new(RefCell::new(FakeState {
            global_engine: Some("xkb:us::eng".to_owned()),
            ..FakeState::default()
        }));
        let mut delivery = delivery(Rc::clone(&state));
        state.borrow_mut().calls.clear();

        delivery.deliver_text("hola, señor").unwrap();

        assert_eq!(
            calls(&state),
            vec![
                Call::GetGlobal,
                Call::SetGlobal(ENGINE_NAME.to_owned()),
                Call::Commit("hola, señor".to_owned()),
                Call::SetGlobal("xkb:us::eng".to_owned()),
            ]
        );
    }

    #[test]
    fn deliver_skips_switching_when_our_engine_is_already_global() {
        let state = Rc::new(RefCell::new(FakeState {
            global_engine: Some(ENGINE_NAME.to_owned()),
            ..FakeState::default()
        }));
        let mut delivery = delivery(Rc::clone(&state));
        state.borrow_mut().calls.clear();

        delivery.deliver_text("hola").unwrap();

        assert_eq!(
            calls(&state),
            vec![Call::GetGlobal, Call::Commit("hola".to_owned())]
        );
    }

    #[test]
    fn commit_failure_still_restores_the_previous_engine() {
        let state = Rc::new(RefCell::new(FakeState {
            global_engine: Some("xkb:us::eng".to_owned()),
            commit_error: Some("commit failed".to_owned()),
            ..FakeState::default()
        }));
        let mut delivery = delivery(Rc::clone(&state));
        state.borrow_mut().calls.clear();

        let error = delivery.deliver_text("hola").unwrap_err();
        assert!(matches!(error, IbusError::Backend(_)));
        assert_eq!(
            calls(&state),
            vec![
                Call::GetGlobal,
                Call::SetGlobal(ENGINE_NAME.to_owned()),
                Call::Commit("hola".to_owned()),
                Call::SetGlobal("xkb:us::eng".to_owned()),
            ]
        );
    }

    #[test]
    fn switch_failure_does_not_commit_or_restore() {
        let state = Rc::new(RefCell::new(FakeState {
            global_engine: Some("xkb:us::eng".to_owned()),
            set_error: Some("cannot find engine".to_owned()),
            ..FakeState::default()
        }));
        let mut delivery = delivery(Rc::clone(&state));
        state.borrow_mut().calls.clear();

        let error = delivery.deliver_text("hola").unwrap_err();
        assert!(matches!(error, IbusError::Backend(_)));
        assert_eq!(
            calls(&state),
            vec![Call::GetGlobal, Call::SetGlobal(ENGINE_NAME.to_owned()),]
        );
    }

    #[test]
    fn global_engine_lookup_error_aborts_before_switching() {
        let state = Rc::new(RefCell::new(FakeState {
            get_error: Some("IBus connection lost".to_owned()),
            ..FakeState::default()
        }));
        let mut delivery = delivery(Rc::clone(&state));
        state.borrow_mut().calls.clear();

        let error = delivery.deliver_text("hola").unwrap_err();
        assert!(matches!(error, IbusError::Backend(_)));
        assert_eq!(calls(&state), vec![Call::GetGlobal]);
    }

    #[test]
    fn empty_text_is_a_noop() {
        let state = Rc::new(RefCell::new(FakeState {
            global_engine: Some("xkb:us::eng".to_owned()),
            ..FakeState::default()
        }));
        let mut delivery = delivery(Rc::clone(&state));
        state.borrow_mut().calls.clear();

        delivery.deliver_text("").unwrap();
        assert!(calls(&state).is_empty());
    }

    #[test]
    fn restore_uses_the_last_known_user_engine_when_global_engine_is_missing() {
        let state = Rc::new(RefCell::new(FakeState {
            global_engine: Some("xkb:us::eng".to_owned()),
            ..FakeState::default()
        }));
        let mut delivery = delivery(Rc::clone(&state));
        state.borrow_mut().calls.clear();

        delivery.deliver_text("one").unwrap();
        state.borrow_mut().global_engine = None;
        state.borrow_mut().calls.clear();
        delivery.deliver_text("two").unwrap();

        assert_eq!(
            calls(&state),
            vec![
                Call::GetGlobal,
                Call::SetGlobal(ENGINE_NAME.to_owned()),
                Call::Commit("two".to_owned()),
                Call::SetGlobal("xkb:us::eng".to_owned()),
            ]
        );
    }

    #[test]
    fn deliver_without_any_previous_engine_commits_without_restore() {
        let state = Rc::new(RefCell::new(FakeState::default()));
        let mut delivery = delivery(Rc::clone(&state));
        state.borrow_mut().calls.clear();

        delivery.deliver_text("hola").unwrap();
        assert_eq!(
            calls(&state),
            vec![
                Call::GetGlobal,
                Call::SetGlobal(ENGINE_NAME.to_owned()),
                Call::Commit("hola".to_owned()),
            ]
        );
    }

    #[test]
    fn text_sink_adapter_maps_errors() {
        let state = Rc::new(RefCell::new(FakeState {
            global_engine: Some("xkb:us::eng".to_owned()),
            commit_error: Some("commit failed".to_owned()),
            ..FakeState::default()
        }));
        let mut delivery = delivery(Rc::clone(&state));

        let error = TextSink::deliver(&mut delivery, "hola").unwrap_err();
        assert!(error.to_string().contains("commit failed"));
    }

    #[test]
    fn bus_errors_are_classified_as_unavailable_or_backend() {
        let io = std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed");
        let unavailable = map_bus_error(
            "CommitText",
            zbus::Error::InputOutput(std::sync::Arc::new(io)),
        );
        assert!(matches!(unavailable, IbusError::Unavailable(_)));
        assert!(unavailable.to_string().contains("CommitText"));
        assert!(unavailable.to_string().contains("IBus connection lost"));

        let backend = map_bus_error("SetGlobalEngine", zbus::Error::Failure("nope".into()));
        assert!(matches!(backend, IbusError::Backend(_)));
        assert!(backend.to_string().contains("SetGlobalEngine"));

        assert!(IbusError::unavailable("down").to_string().contains("down"));
        assert!(IbusError::backend("bad").to_string().contains("bad"));
    }
}
