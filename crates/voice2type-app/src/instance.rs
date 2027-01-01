use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use fs4::FileExt;
use interprocess::ConnectWaitMode;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{ConnectOptions, GenericNamespaced, ListenerOptions, ToNsName};
use voice2type_core::ipc::{IpcCommand, MAX_IPC_MESSAGE_BYTES, encode_command};

pub struct InstanceLock {
    _file: File,
}

pub fn acquire_lock(path: &Path) -> Result<Option<InstanceLock>, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create the instance lock directory: {error}"))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(|error| format!("could not open the instance lock file: {error}"))?;
    match FileExt::try_lock(&file) {
        Ok(()) => Ok(Some(InstanceLock { _file: file })),
        Err(fs4::TryLockError::WouldBlock) => Ok(None),
        Err(fs4::TryLockError::Error(error)) => {
            Err(format!("could not lock the instance file: {error}"))
        }
    }
}

fn endpoint(name: &str) -> Result<interprocess::local_socket::Name<'_>, String> {
    name.to_ns_name::<GenericNamespaced>()
        .map_err(|error| format!("could not build the IPC endpoint name: {error}"))
}

pub struct IpcServer {
    _join: JoinHandle<()>,
}

impl IpcServer {
    pub fn start(
        name: String,
        on_command: impl Fn(IpcCommand) + Send + 'static,
    ) -> Result<Self, String> {
        let socket_name = endpoint(&name)?;
        let listener = ListenerOptions::new()
            .name(socket_name)
            .create_sync()
            .map_err(|error| format!("could not listen on the IPC endpoint: {error}"))?;
        let join = thread::Builder::new()
            .name("voice2type-ipc".to_string())
            .spawn(move || {
                for connection in listener.incoming() {
                    let Ok(mut stream) = connection else {
                        continue;
                    };
                    let _ = stream.set_recv_timeout(Some(Duration::from_millis(500)));
                    let _ = stream.set_send_timeout(Some(Duration::from_millis(500)));
                    let mut buffer = [0u8; MAX_IPC_MESSAGE_BYTES + 1];
                    let mut length = 0usize;
                    loop {
                        if length >= buffer.len() {
                            break;
                        }
                        match stream.read(&mut buffer[length..]) {
                            Ok(0) => break,
                            Ok(count) => {
                                length += count;
                                if buffer[..length]
                                    .iter()
                                    .any(|byte| *byte == b'\n' || *byte == b'\r')
                                {
                                    break;
                                }
                                if length == buffer.len() {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    match IpcCommand::parse_bytes(&buffer[..length]) {
                        Ok(command) => {
                            on_command(command);
                            let _ = stream.write_all(b"OK\n");
                            let _ = stream.flush();
                        }
                        Err(_) => {
                            let _ = stream.write_all(b"ERR\n");
                            let _ = stream.flush();
                        }
                    }
                }
            })
            .map_err(|error| format!("could not start the IPC listener thread: {error}"))?;
        Ok(Self { _join: join })
    }
}

pub fn send_command(name: &str, command: IpcCommand) -> Result<(), String> {
    let socket_name = endpoint(name)?;
    let mut stream = ConnectOptions::new()
        .name(socket_name)
        .wait_mode(ConnectWaitMode::Timeout(Duration::from_millis(800)))
        .connect_sync()
        .map_err(|error| format!("could not connect to the running instance: {error}"))?;
    let _ = stream.set_recv_timeout(Some(Duration::from_millis(1500)));
    let _ = stream.set_send_timeout(Some(Duration::from_millis(1500)));
    let mut message = encode_command(command).to_vec();
    message.push(b'\n');
    stream
        .write_all(&message)
        .map_err(|error| format!("could not send the command: {error}"))?;
    stream
        .flush()
        .map_err(|error| format!("could not flush the command: {error}"))?;
    let mut reply = [0u8; 16];
    let mut length = 0usize;
    loop {
        match stream.read(&mut reply[length..]) {
            Ok(0) => break,
            Ok(count) => {
                length += count;
                if reply[..length].contains(&b'\n') || length == reply.len() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    if reply[..length].starts_with(b"OK") {
        Ok(())
    } else {
        Err("the running instance did not accept the command".to_string())
    }
}

pub fn forward_with_retries(name: &str, command: IpcCommand) -> Result<(), String> {
    let mut last_error = String::new();
    for attempt in 0..12 {
        match send_command(name, command) {
            Ok(()) => return Ok(()),
            Err(error) => last_error = error,
        }
        if attempt < 11 {
            thread::sleep(Duration::from_millis(150));
        }
    }
    Err(format!(
        "Voice2Type is already running but not responding ({last_error})"
    ))
}
