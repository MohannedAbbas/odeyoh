use std::collections::HashMap;

use zbus::zvariant::{StructureBuilder, Value};

/// Engine name registered with IBus.
pub const ENGINE_NAME: &str = "odeyoh-stt";
/// Component name registered with IBus.
pub const COMPONENT_NAME: &str = "org.freedesktop.IBus.Odeyoh";

pub(crate) const IBUS_SERVICE: &str = "org.freedesktop.IBus";
pub(crate) const IBUS_PATH: &str = "/org/freedesktop/IBus";
pub(crate) const IBUS_INTERFACE: &str = "org.freedesktop.IBus";
pub(crate) const ENGINE_PATH: &str = "/org/freedesktop/IBus/Engine/Odeyoh";
pub(crate) const FACTORY_PATH: &str = "/org/freedesktop/IBus/Factory";
pub(crate) const ENGINE_INTERFACE: &str = "org.freedesktop.IBus.Engine";
pub(crate) const FACTORY_INTERFACE: &str = "org.freedesktop.IBus.Factory";

fn empty_attach() -> HashMap<String, Value<'static>> {
    HashMap::new()
}

/// Serialize an `IBusText` object: `(sa{sv}sv)`.
pub(crate) fn ibus_text_value(text: &str) -> Value<'static> {
    let attr_list = Value::from(("IBusAttrList", empty_attach(), Vec::<Value<'static>>::new()));
    Value::from(("IBusText", empty_attach(), text.to_owned(), attr_list))
}

/// Serialize an `IBusEngineDesc`: `(sa{sv}ssssssssussssssss)`.
fn engine_desc_value() -> Value<'static> {
    // IBus serializes 19 fields; zvariant's tuple conversions stop at 16, so
    // build the structure field by field.
    let structure = StructureBuilder::new()
        .add_field("IBusEngineDesc")
        .add_field(empty_attach())
        .add_field(ENGINE_NAME)
        .add_field("odeyoh dictation")
        .add_field("Speech-to-text dictation into the focused field")
        .add_field("en")
        .add_field("MIT OR Apache-2.0")
        .add_field("odeyoh")
        .add_field("")
        .add_field("default")
        .add_field(0u32)
        .add_field("")
        .add_field("")
        .add_field("")
        .add_field("")
        .add_field("")
        .add_field(env!("CARGO_PKG_VERSION"))
        .add_field("")
        .add_field("")
        .build()
        .expect("IBusEngineDesc structure is non-empty");
    Value::from(structure)
}

/// Serialize an `IBusComponent`: `(sa{sv}ssssssssavav)`.
pub(crate) fn component_value() -> Value<'static> {
    let structure = StructureBuilder::new()
        .add_field("IBusComponent")
        .add_field(empty_attach())
        .add_field(COMPONENT_NAME)
        .add_field("odeyoh dictation")
        .add_field(env!("CARGO_PKG_VERSION"))
        .add_field("MIT OR Apache-2.0")
        .add_field("odeyoh")
        .add_field("")
        .add_field("")
        .add_field("")
        .add_field(Vec::<Value<'static>>::new())
        .add_field(vec![engine_desc_value()])
        .build()
        .expect("IBusComponent structure is non-empty");
    Value::from(structure)
}

/// Read the engine name from an `IBusEngineDesc` value (optionally wrapped in
/// a variant, which is what `GetGlobalEngine` returns).
pub(crate) fn global_engine_name(value: &Value<'_>) -> Option<String> {
    let value = match value {
        Value::Value(inner) => inner.as_ref(),
        other => other,
    };
    let Value::Structure(structure) = value else {
        return None;
    };
    match structure.fields().get(2) {
        Some(Value::Str(name)) if !name.is_empty() => Some(name.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::{Structure, Value};

    use super::*;

    fn as_structure<'a>(value: &'a Value<'a>) -> &'a Structure<'a> {
        let Value::Structure(structure) = value else {
            panic!("expected a structure, got {value:?}");
        };
        structure
    }

    fn text_field<'a>(value: &'a Value<'a>, index: usize) -> &'a str {
        match as_structure(value).fields().get(index) {
            Some(Value::Str(text)) => text.as_str(),
            other => panic!("field {index} is not a string: {other:?}"),
        }
    }

    #[test]
    fn ibus_text_value_has_the_ibus_text_wire_layout() {
        let value = ibus_text_value("hola, señor");
        let fields = as_structure(&value);

        assert_eq!(fields.signature().to_string(), "(sa{sv}sv)");
        assert_eq!(text_field(&value, 0), "IBusText");
        assert_eq!(text_field(&value, 2), "hola, señor");

        let attr_list = fields.fields().get(3).expect("attr list");
        let Value::Value(attr_list) = attr_list else {
            panic!("IBusText attributes must be variant-wrapped: {attr_list:?}");
        };
        let attr_list = as_structure(attr_list);
        assert_eq!(attr_list.signature().to_string(), "(sa{sv}av)");
        assert_eq!(attr_list.fields().len(), 3);
        assert!(matches!(&attr_list.fields()[2], Value::Array(a) if a.is_empty()));

        let attachments = fields.fields().get(1).expect("attachments");
        assert!(matches!(attachments, Value::Dict(_)));
    }

    #[test]
    fn engine_desc_and_component_have_the_variant_layout_ibus_expects() {
        let desc = engine_desc_value();
        let desc_structure = as_structure(&desc);
        assert_eq!(
            desc_structure.signature().to_string(),
            "(sa{sv}ssssssssussssssss)"
        );
        assert_eq!(text_field(&desc, 0), "IBusEngineDesc");
        assert_eq!(text_field(&desc, 2), ENGINE_NAME);
        assert_eq!(text_field(&desc, 3), "odeyoh dictation");
        assert_eq!(text_field(&desc, 5), "en");
        assert_eq!(text_field(&desc, 6), "MIT OR Apache-2.0");
        assert_eq!(text_field(&desc, 7), "odeyoh");
        assert_eq!(text_field(&desc, 9), "default");
        assert_eq!(desc_structure.fields().len(), 19);
        assert!(matches!(&desc_structure.fields()[10], Value::U32(0)));

        let component = component_value();
        let component_structure = as_structure(&component);
        assert_eq!(
            component_structure.signature().to_string(),
            "(sa{sv}ssssssssavav)"
        );
        assert_eq!(text_field(&component, 0), "IBusComponent");
        assert_eq!(text_field(&component, 2), COMPONENT_NAME);
        assert_eq!(text_field(&component, 3), "odeyoh dictation");
        assert_eq!(component_structure.fields().len(), 12);
        assert!(matches!(&component_structure.fields()[10], Value::Array(a) if a.is_empty()));

        let Value::Array(engines) = &component_structure.fields()[11] else {
            panic!("component engines must be an array");
        };
        assert_eq!(engines.signature().to_string(), "av");
        assert_eq!(engines.len(), 1);
        let Value::Value(engine) = &engines.inner()[0] else {
            panic!("component engine must be variant-wrapped");
        };
        assert_eq!(
            as_structure(engine).signature().to_string(),
            "(sa{sv}ssssssssussssssss)"
        );
        assert_eq!(text_field(engine, 2), ENGINE_NAME);
    }

    #[test]
    fn global_engine_name_reads_a_variant_wrapped_engine_desc() {
        let value = Value::Value(Box::new(engine_desc_value()));
        assert_eq!(global_engine_name(&value).as_deref(), Some(ENGINE_NAME));

        let bare = engine_desc_value();
        assert_eq!(global_engine_name(&bare).as_deref(), Some(ENGINE_NAME));
        assert_eq!(global_engine_name(&Value::U32(7)), None);
    }
}
