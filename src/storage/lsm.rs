use std::collections::HashMap;
use std::io::BufRead;
use std::io::Read;
use std::io::Write;
use std::str::FromStr;

use crate::storage::base;
use crate::storage::models;
use crate::types::Deserializable;
use crate::types::{self, Serializable};

const WAL_DEFAULT_FILE_NAME: &str = "kvdb_wal_1.kvwal";


/// LSM implementation for key-value storage.
/// Note: the current version is not real LSM yet,
/// as it just stores all data in a single WAL file and
/// restores from it on startup.
pub struct LsmStorage {
    key_value_map: HashMap<types::Key, types::Value>,
    storage_path: std::path::PathBuf,
    wal_writer: std::io::BufWriter<std::fs::File>,
}

impl LsmStorage {
    pub fn new(storage_path: &std::path::Path) -> types::Result<LsmStorage> {
        let storage_path = std::path::PathBuf::from(storage_path);
        let restored_key_values_map = Self::restore(&storage_path)?;
        let wal_writer = Self::open_wal_writer(&storage_path)?;
        Ok(
            LsmStorage {
                key_value_map: restored_key_values_map,
                storage_path: std::path::PathBuf::from(storage_path),
                wal_writer: wal_writer,
            }
        )
    }

    fn wal_file_path(storage_path: &std::path::Path) -> types::Result<std::path::PathBuf> {
        Ok(storage_path.join(std::path::PathBuf::from_str(WAL_DEFAULT_FILE_NAME)?))
    }

    fn restore(storage_path: &std::path::Path) -> types::Result<HashMap<types::Key, types::Value>> {
        let reader_opt = Self::open_wal_reader(storage_path)?;
        if reader_opt.is_none() {
            return Ok(HashMap::new());
        }

        let mut reader = reader_opt.unwrap();
        let mut restored_key_values_map: HashMap<types::Key, types::Value> = HashMap::new();
        while !reader.fill_buf()?.is_empty() {
            let next_wal_entry = models::WalEntry::deserialize(&mut reader)?;
            match next_wal_entry {
                models::WalEntry::SetKey { key, value } => {
                    restored_key_values_map.insert(key, value);
                },
                models::WalEntry::RemoveKey { key } => {
                    restored_key_values_map.remove(&key);
                }
            }
        }

        Ok(restored_key_values_map)
    }

    fn open_wal_writer(storage_path: &std::path::Path) -> types::Result<std::io::BufWriter<std::fs::File>> {
        let file_path = Self::wal_file_path(storage_path)?;
        let file = std::fs::File::create(file_path)?;
        let writer = std::io::BufWriter::new(file);
        Ok(writer)
    }

    fn open_wal_reader(storage_path: &std::path::Path) -> types::Result<Option<std::io::BufReader<std::fs::File>>> {
        let file_path = Self::wal_file_path(storage_path)?;
        if !file_path.exists() {
            return Ok(None);
        }
        let file = std::fs::File::open(file_path)?;
        let reader = std::io::BufReader::new(file);
        Ok(Some(reader))
    }

    fn write(&mut self, wal_entry_opt: Option<models::WalEntry>) -> types::Result<()> {
        // TODO: now we reuse the same serialization implementation as for the network protocol.
        // It works fine as we have simple types, same interface and no need for optimization
        // of file system vs network writes. For better specialization, we need to create separate
        // internal representation of data models and implement serialize()/deserialize() for it.
        
        if let Some(wal_entry) = wal_entry_opt {
            wal_entry.serialize(&mut self.wal_writer)?;
        }
        self.wal_writer.flush()?;
        Ok(())
    }
}

impl base::KvStorage for LsmStorage {
    fn set(&mut self, key: types::Key, value: types::Value) -> types::Result<()> {
        self.key_value_map.insert(key.clone(), value.clone());
        let wal_entry = models::WalEntry::SetKey { key, value };
        self.write(Some(wal_entry))?;
        Ok(())
    }

    fn get(&mut self, key: types::Key) -> types::Result<Option<types::Value>> {
        let value_opt = self.key_value_map.get(&key);
        match value_opt {
            Some(value) => return Ok(Some(value.clone())),
            None => return Ok(None),
        }
    }

    fn remove(&mut self, key: types::Key) -> types::Result<bool> {
        let value_opt = self.key_value_map.remove(&key);
        let wal_entry = models::WalEntry::RemoveKey { key };
        self.write(Some(wal_entry))?;
        Ok(value_opt.is_some())
    }
}
