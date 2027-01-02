use crate::types;


// A single record written in WAL.
// It can be a record upsert or a tombstone.
#[derive(PartialEq, Debug)]
pub enum WalEntry {
    SetKey { key: types::Key, value: types::Value },
    RemoveKey { key: types::Key },
}

impl types::Serializable for WalEntry {
    fn serialize(&self, stream: &mut dyn std::io::Write) -> types::Result<()> {
        match self {
            WalEntry::SetKey { key, value } => {
                stream.write(&[b's'])?;
                key.serialize(stream)?;
                value.serialize(stream)?;
            },
            WalEntry::RemoveKey { key } => {
                stream.write(&[b'r'])?;
                key.serialize(stream)?;
            },
        };
        Ok(())
    }
}

impl types::Deserializable for WalEntry {
    fn deserialize(stream: &mut dyn std::io::Read) -> types::Result<Self> where Self: Sized {
        let entry_type = u8::deserialize(stream)? as char;
        match entry_type {
            's' => {
                let key: types::Key = types::Deserializable::deserialize(stream)?;
                let value: types::Value = types::Deserializable::deserialize(stream)?;
                Ok(WalEntry::SetKey { key, value })
            },
            'r' => {
                let key: types::Key = types::Deserializable::deserialize(stream)?;
                Ok(WalEntry::RemoveKey { key })
            },
            _ => {
                Err(Box::from(format!("Unknown command type '{}'", entry_type)))
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use crate::types::{Deserializable, Result, Serializable, Value};
    use super::WalEntry;

    fn check_serialize(value: WalEntry) {
        let mut buffer = vec![];
        value.serialize(&mut buffer).unwrap();
        let mut reader = std::io::Cursor::new(buffer);
        let deserialized: WalEntry = Deserializable::deserialize(&mut reader).unwrap();
        assert_eq!(value, deserialized);
    }

    /// Check that wal entries can be correctly serialized and deserialized.
    #[test]
    fn test_serialize_set() {
        check_serialize(
            WalEntry::SetKey { key: "key".to_string(), value: Value::String { value: "value".to_string() } }
        );
        check_serialize(WalEntry::SetKey { key: "1".to_string(), value: Value::String { value: "42".to_string() } });
        check_serialize(WalEntry::SetKey { key: "".to_string(), value: Value::String { value: "".to_string() } });
        check_serialize(WalEntry::RemoveKey { key: "key".to_string() });
        check_serialize(WalEntry::RemoveKey { key: "42".to_string() });
        check_serialize(WalEntry::RemoveKey { key: "".to_string() });
    }

    /// Check that deserialize raises EOF error if a WalEntry is truncated.
    #[test]
    fn test_not_enough_bytes() {
        let value = WalEntry::SetKey {
            key: "key".to_string(),
            value: Value::String { value: "value".to_string() },
        };
        let mut buffer = vec![];
        value.serialize(&mut buffer).unwrap();

        let trimmed_buffer = &buffer[..buffer.len() - 2];
        let mut reader = std::io::Cursor::new(trimmed_buffer);

        let result: Result<WalEntry> = Deserializable::deserialize(&mut reader);
        assert!(result.is_err());
        let err = result.err().unwrap();
        let io_error_cast_result = err.downcast::<std::io::Error>();
        assert!(io_error_cast_result.is_ok());
        let io_error = io_error_cast_result.unwrap();
        assert!(
            io_error.kind() == std::io::ErrorKind::InvalidData ||
            io_error.kind() == std::io::ErrorKind::UnexpectedEof
        );
    }
}
