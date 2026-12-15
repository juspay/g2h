include!(concat!(env!("OUT_DIR"), "/fixture.rs"));

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Label(String);

impl Label {
    fn into_string(self) -> String {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::{Label, Location, LocationTyped, Record, RecordTyped};
    use prost::Message;

    #[test]
    fn typed_models_round_trip_through_the_original_wire_messages() {
        for label in [None, Some(""), Some("example")] {
            let wire = Record {
                label: label.map(str::to_owned),
                tags: vec!["".to_owned(), "sample".to_owned()],
                count: 2,
            };
            let bytes = wire.encode_to_vec();

            let typed = RecordTyped::from(Record::decode(bytes.as_slice()).unwrap());
            assert_eq!(typed.label, label.map(|value| Label(value.to_owned())));
            assert_eq!(
                typed.tags,
                [Label(String::new()), Label("sample".to_owned())]
            );
            assert_eq!(typed.count, 2);
            assert_eq!(Record::from(typed).encode_to_vec(), bytes);
        }
    }

    #[test]
    fn the_same_adapter_works_for_another_message_and_field() {
        let typed = LocationTyped::from(Location {
            street: "Example Street".to_owned(),
        });
        assert_eq!(typed.street, Label("Example Street".to_owned()));
    }
}
