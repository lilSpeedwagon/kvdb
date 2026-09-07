use std::io;
use std::io::Write;
use std::net;
use std::time;

use crate::types;
use crate::types::{Deserializable, Serializable};
use crate::proto;

// A simple KVDB client built on top of TCP.
pub struct Client {
    socket: Option<net::TcpStream>,
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Some(err) = self.close().err() {
            log::error!("Cannot close client: {}", err);
        }
    }
}

impl Client {
    pub fn new() -> Self {
        Client{
            socket: None
        }
    }

    fn get_socket(&mut self) -> types::Result<&mut net::TcpStream> {
        if !self.socket.is_some() {
            return Err(Box::from(format!("Client socket is not connected")));
        }
        Ok(self.socket.as_mut().unwrap())
    }

    /// Connect to a remote server with the given address.
    pub fn connect(&mut self, host: String, port: u32, timeout: time::Duration) -> types::Result<()> {
        if self.socket.is_some() {
            log::debug!("The client socket already was in use. Reopen at {}:{}", host, port);
            self.close()?;
        }

        let addr = format!("{}:{}", host, port);
        log::debug!("Connecting to {}...", addr);
        let socket = net::TcpStream::connect(addr)?;
        socket.set_read_timeout(Some(timeout))?;
        self.socket = Some(socket);
        log::debug!("Connected. Read timeout {}s", timeout.as_secs_f32());
        Ok(())
    }

    /// Close the current connection if some.
    pub fn close(&mut self) -> types::Result<()> {
        if !self.is_connected() {
            log::debug!("The client socket is already closed.");
            return Ok(());
        }

        let socket = self.get_socket()?;
        if let Err(err) = socket.flush() {
            log::warn!("Cannot flush client socket: {}", err);
        }
        if let Err(err) = socket.shutdown(net::Shutdown::Both) {
            log::warn!("Cannot close client socket: {}", err);
        }
        self.socket = None;

        Ok(())
    }

    /// Returns `true` if the client is connected to a remote server.
    pub fn is_connected(&mut self) -> bool {
        if self.socket.is_some() {
            // Try to peek some data from the socket (without removing data from buffer).
            // If it fails with an error, then the socket is closed.
            let mut buf = vec![0u8, 1];
            return match self.socket.as_mut().unwrap().peek(&mut buf) {
                Ok(bytes_available) => bytes_available > 0,
                Err(_) => false,
            }
        }
        return false;
    }

    fn serialize(cmd: types::Command) -> types::Result<Vec<u8>> {
        let request_command = proto::models::RequestCommand{
            id: 0,
            command: cmd,
        };
        let commands = vec![request_command];
        let commands_count = commands.len();
        let mut body_buffer: Vec<u8> = vec!();
        for cmd in commands {
            cmd.serialize(&mut body_buffer)?;
        }
        
        let header = proto::models::RequestHeader{
            version: proto::version::PROTO_VERSION,
            keep_alive: 0u8,  // TODO: support keep alive
            reserved: 0u8,
            command_count: commands_count as u32,
            body_size: body_buffer.len() as u32,
            reserved2: 0u32,
        };
        
        let mut buffer = vec![];
        header.serialize(&mut buffer)?;
        buffer.append(&mut body_buffer);

        Ok(buffer)
    }

    /// Run a single command on a remote server.
    /// The client must be connected to a remote server.
    pub fn execute(&mut self, cmd: types::Command) -> types::Result<types::CommandResult> {
        let socket = self.get_socket()?;
        
        log::debug!("Sending command {}", cmd);
        let request_data = Self::serialize(cmd)?;
        socket.write(&request_data)?;

        let mut reader = io::BufReader::new(socket);
        let mut response = proto::models::Response::deserialize(&mut reader)?;

        if response.commands.len() < 1 {
            return Err(
                Box::from(format!("Command result is not found"))
            );
        }
        let result_or_err = response.commands.remove(0).result;

        match result_or_err {
            proto::models::CommandResultOrError::Result{ result } => {
                Ok(result)
            },
            proto::models::CommandResultOrError::Error{ error_message } => {
                Err(
                    Box::from(format!("Command execution error: {}", error_message))
                )
            },
        }
    }
}
