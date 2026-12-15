use std::{error::Error, fs, path::Path};

use prost_reflect::{Cardinality, DescriptorPool, Kind, Value};

/// Rust conversions for a Protobuf string field in a generated typed model.
///
/// Both functions consume their input so an adapter can move the string
/// without allocating. The original Prost message retains its wire type.
pub struct StringAdapter {
    value_type: String,
    from_wire: String,
    into_wire: String,
}

impl StringAdapter {
    /// Provide Rust paths for the value type and the two conversion functions.
    pub fn new(
        value_type: impl Into<String>,
        from_wire: impl Into<String>,
        into_wire: impl Into<String>,
    ) -> Self {
        Self {
            value_type: value_type.into(),
            from_wire: from_wire.into(),
            into_wire: into_wire.into(),
        }
    }
}

pub(crate) fn register(
    adapters: &[(String, StringAdapter)],
    config: &mut prost_build::Config,
    protos: &[impl AsRef<Path>],
    includes: &[impl AsRef<Path>],
) -> Result<(), Box<dyn Error>> {
    if adapters.is_empty() {
        return Ok(());
    }

    // Keep the original descriptor bytes so custom options remain available.
    let temporary = tempfile::tempdir()?;
    let path = temporary.path().join("descriptors.bin");
    prost_build::Config::new()
        .file_descriptor_set_path(&path)
        .load_fds(protos, includes)?;
    let pool = DescriptorPool::decode(fs::read(path)?.as_slice())?;

    let extensions = adapters
        .iter()
        .map(|(name, adapter)| {
            let extension = pool
                .get_extension_by_name(name)
                .ok_or_else(|| format!("unknown string adapter option {name}"))?;
            if extension.containing_message().full_name() != "google.protobuf.FieldOptions"
                || extension.kind() != Kind::Bool
                || extension.is_list()
            {
                return Err(format!("{name} must be a singular boolean field option"));
            }
            Ok((extension, adapter))
        })
        .collect::<Result<Vec<_>, String>>()?;

    for message in pool.all_messages() {
        let mut adapted = false;
        for field in message.fields() {
            let options = field.options();
            let mut matching = extensions
                .iter()
                .filter(|(option, _)| options.get_extension(option).as_ref() == &Value::Bool(true));
            let Some((_, adapter)) = matching.next() else {
                continue;
            };
            if matching.next().is_some() {
                return Err(format!("multiple adapters for {}", field.full_name()).into());
            }
            if field.kind() != Kind::String
                || field
                    .containing_oneof()
                    .is_some_and(|oneof| !oneof.is_synthetic())
            {
                return Err(
                    format!("expected a string outside a oneof: {}", field.full_name()).into(),
                );
            }

            let cardinality = match field.cardinality() {
                Cardinality::Repeated => "repeated",
                _ if field.supports_presence() => "optional",
                _ => "singular",
            };
            config.field_attribute(
                format!(".{}", field.full_name()),
                format!(
                    "#[g2h_typed(value_type = {:?}, from_wire = {:?}, into_wire = {:?}, cardinality = {cardinality:?})]",
                    adapter.value_type, adapter.from_wire, adapter.into_wire,
                ),
            );
            adapted = true;
        }
        if adapted {
            config.message_attribute(
                format!(".{}", message.full_name()),
                "#[derive(::g2h_derive::TypedMessage)]",
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_field_when_an_option_is_used_on_a_non_string() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("fixture.proto");
        fs::write(
            &path,
            r#"
            syntax = "proto3";
            package fixture;
            import "google/protobuf/descriptor.proto";
            extend google.protobuf.FieldOptions { bool typed = 50001; }
            message Record { int32 count = 1 [(typed) = true]; }
            "#,
        )
        .unwrap();

        let error = register(
            &[(
                "fixture.typed".to_owned(),
                StringAdapter::new("crate::Label", "crate::Label", "crate::Label::into_string"),
            )],
            &mut prost_build::Config::new(),
            &[path],
            &[directory.path()],
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "expected a string outside a oneof: fixture.Record.count"
        );
    }
}
