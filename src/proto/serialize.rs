use std::io;
use std::mem;

use crate::types;

// Data size is written as 64-bit bin-endian unsigned integer.
// This way data passed via disk/network can be correctly interpreted by other clients/servers.
type SizeT = u64;
const SIZE_LEN: usize = mem::size_of::<SizeT>();
const MAX_ALLOC_SIZE: usize = 1_000_000_000;


macro_rules! impl_read_from_stream {
    ($($t:ty),*) => {
        $(
            impl types::Deserializable for $t {
                fn deserialize(stream: &mut dyn io::Read) -> types::Result<Self> {
                    const TYPE_SIZE: usize = mem::size_of::<$t>();
                    let mut buffer = [0u8; TYPE_SIZE];

                    let bytes_count = stream.read(&mut buffer)?;
                    if bytes_count != TYPE_SIZE {
                        return Err(
                            Box::new(
                                io::Error::new(
                                    io::ErrorKind::InvalidData,
                                    format!("Not enough bytes to read {}", std::any::type_name::<$t>()),
                                ),
                            ),
                        );
                    }

                    Ok(<$t>::from_be_bytes(buffer))
                }
            }
        )*
    };
}

impl_read_from_stream!(u8, u16, u32, u64, i8, i16, i32, i64, f32, f64);


impl<T: types::Deserializable> types::Deserializable for Option<T> {
    fn deserialize(stream: &mut dyn io::Read) -> types::Result<Option<T>> {
        let mut buffer = [0u8; 1];
        let bytes_count = stream.read(&mut buffer)?;
        if bytes_count != 1 {
            return Err(
                Box::new(
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Not enough bytes to read {}", std::any::type_name::<T>()),
                    ),
                ),
            );
        }

        let has_value = buffer[0] != 0;
        if has_value {
            let value = T::deserialize(stream)?;
            Ok(Some(value))
        } else {
            Ok(None)
        }
    }
}


impl types::Deserializable for String {
    fn deserialize(stream: &mut dyn io::Read) -> types::Result<Self> {
        let mut size_buffer = [0u8; SIZE_LEN];
        stream.read_exact(&mut size_buffer)?;
        let size = u64::from_be_bytes(size_buffer) as usize;

        if size > MAX_ALLOC_SIZE {
            log::warn!(
                "Trying to allocate {} bytes when deserializing a string. Max allowed value size is {}",
                size,
                MAX_ALLOC_SIZE,
            );
            return Err(
                Box::new(
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                         format!("Cannot deserialize a string of size {}", size),
                    )
                )
            )
        }

        let mut str_buffer = vec![0u8; size];
        str_buffer.reserve(size);
        stream.read_exact(&mut str_buffer[..])?;

        match String::from_utf8(str_buffer) {
            Ok(result) => Ok(result),
            Err(err) => {
                Err(
                    Box::new(
                        io::Error::new(io::ErrorKind::InvalidData, err.to_string())
                    )
                )
            }
        }
    }
}


impl<T: types::Deserializable> types::Deserializable for Vec<T> {
    fn deserialize(stream: &mut dyn io::Read) -> types::Result<Self> {
        let mut size_buffer = [0u8; SIZE_LEN];
        stream.read_exact(&mut size_buffer)?;
        let size = u64::from_be_bytes(size_buffer) as usize;

        let size_in_bytes = size * mem::size_of::<T>();
        if size_in_bytes > MAX_ALLOC_SIZE {
            log::warn!(
                "Trying to allocate {} bytes when deserializing an array. Max allowed value size is {}",
                size_in_bytes,
                MAX_ALLOC_SIZE,
            );
            return Err(
                Box::new(
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                         format!("Cannot deserialize an array of size {}", size),
                    )
                )
            )
        }

        let mut values_buffer = vec![];
        values_buffer.reserve(size);
        for _ in 0..size {
            let val: T = types::Deserializable::deserialize(stream)?;
            values_buffer.push(val);
        }
        Ok(values_buffer)
    }
}


macro_rules! impl_write_to_stream {
    ($($t:ty),*) => {
        $(
            impl types::Serializable for $t {
                fn serialize(&self, stream: &mut dyn io::Write) -> types::Result<()> {
                    let bytes = self.to_be_bytes();
                    stream.write(&bytes)?;
                    Ok(())
                }
            }
        )*
    };
}

impl_write_to_stream!(u8, u16, u32, u64, i8, i16, i32, i64, f32, f64);


impl<T: types::Serializable> types::Serializable for Option<T> {
    fn serialize(&self, stream: &mut dyn io::Write) -> types::Result<()> {
        let expected_size = mem::size_of::<T>() + 1;
        let mut buffer: Vec<u8> = vec![];
        buffer.reserve(expected_size);
        
        let has_value = self.is_some();
        let bytes = if has_value {[1u8]} else {[0u8]};
        buffer.extend(bytes);

        if self.is_some() {
            self.as_ref().unwrap().serialize(&mut buffer)?;
        }

        stream.write(&buffer)?;
        Ok(())
    }
}


impl types::Serializable for String {
    fn serialize(&self, stream: &mut dyn io::Write) -> types::Result<()> {
        let expected_size = SIZE_LEN + mem::size_of::<u8>() * self.len();
        let mut buffer = vec![];
        buffer.reserve(expected_size);

        let len = self.len() as u64;
        buffer.extend(len.to_be_bytes());
        buffer.extend(self.as_bytes());

        stream.write(&buffer)?;

        Ok(())
    }
}

impl <T: types::Serializable> types::Serializable for Vec<T> {
    fn serialize(&self, stream: &mut dyn io::Write) -> types::Result<()> {
        let expected_size = SIZE_LEN + mem::size_of::<T>() * self.len();
        let mut buffer: Vec<u8> = vec![];
        buffer.reserve(expected_size);
        
        let len = self.len() as u64;
        buffer.extend(len.to_be_bytes());
        for element in self {
            element.serialize(&mut buffer)?;
        }

        stream.write(&buffer)?;

        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use types::Serializable;
    use std::str::FromStr;
    use super::*;

    fn check_serialize<T>(value: T)
        where T: types::Serializable,
              T: types::Deserializable,
              T: PartialEq,
              T: std::fmt::Debug {
        let mut buffer = vec![];
        value.serialize(&mut buffer).unwrap();
        let mut reader = std::io::Cursor::new(buffer);
        let deserialized: T = types::Deserializable::deserialize(&mut reader).unwrap();
        assert_eq!(value, deserialized);
    }

    fn check_serialize_opt<T>(value: Option<T>)
        where T: types::Serializable,
              T: types::Deserializable,
              T: PartialEq,
              T: std::fmt::Debug {
        let mut buffer = vec![];
        value.serialize(&mut buffer).unwrap();
        let mut reader = std::io::Cursor::new(buffer);
        let deserialized: Option<T> = types::Deserializable::deserialize(&mut reader).unwrap();
        assert_eq!(value, deserialized);
    }

    fn check_serialize_vec<T>(value: Vec<T>)
        where T: types::Serializable,
              T: types::Deserializable,
              T: PartialEq,
              T: std::fmt::Debug {
        let mut buffer = vec![];
        value.serialize(&mut buffer).unwrap();
        let mut reader = std::io::Cursor::new(buffer);
        let deserialized: Vec<T> = types::Deserializable::deserialize(&mut reader).unwrap();
        assert_eq!(value, deserialized);
    }

    fn check_truncated_error<T>(value: T, truncate_size: usize)
        where T: types::Serializable,
              T: types::Deserializable {
        let mut buffer = vec![];
        value.serialize(&mut buffer).unwrap();

        let trimmed_buffer = &buffer[..buffer.len() - truncate_size];
        let mut reader = std::io::Cursor::new(trimmed_buffer);

        let result: types::Result<T> = types::Deserializable::deserialize(&mut reader);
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

    /// Check that values of numeric types can be correctly serialized and then deserialized.
    #[test]
    fn test_serialize_numeric() {
        check_serialize(42u8);
        check_serialize(42u16);
        check_serialize(42u32);
        check_serialize(42u64);
        check_serialize(42i8);
        check_serialize(42i16);
        check_serialize(42i32);
        check_serialize(42i64);
        check_serialize(42f32);
        check_serialize(42f64);
    }

    /// Check that values of string type can be correctly serialized and then deserialized.
    #[test]
    fn test_serialize_string() {
        for value in [String::from_str("").unwrap(), String::from_str("hello").unwrap()] {
            check_serialize(value);
        }
    }

    /// Check that values of string type can be correctly serialized and then deserialized.
    #[test]
    fn test_serialize_option() {
        check_serialize_opt(None::<u8>);
        check_serialize_opt(None::<String>);
        check_serialize_opt(None::<Vec<i64>>);
        check_serialize_opt(Some(42u8));
        check_serialize_opt(Some(String::from_str("hello").unwrap()));
        check_serialize_opt(Some(vec![0i64, 42i64]));
    }

    /// Check that values of string type can be correctly serialized and then deserialized.
    #[test]
    fn test_serialize_vector() {
        check_serialize_vec(Vec::<u32>::new());
        check_serialize_vec(vec![0u32, 42u32]);
        check_serialize_vec(vec![String::from_str("hello").unwrap()]);
    }

    /// Check that a serialized and truncated value cannot be deserialized and causes an IO error.
    #[test]
    fn test_deserialize_truncated() {
        check_truncated_error(42u8, 1);
        check_truncated_error("hello".to_string(), 2);
        check_truncated_error(None::<u8>, 1);
        check_truncated_error(Some(42u8), 1);
        check_truncated_error(Vec::<u32>::new(), 1);
        check_truncated_error(vec![0u32, 42u32], 3);
    }
}
