use super::{last_error, wide};
use crate::ipc::{Request, Response, MAX_MESSAGE, PIPE_NAME};
use crate::{CoreError, Result};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FlushFileBuffers, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, WaitNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

const MAX_CLIENTS: usize = 4;

fn ipc(e: impl std::fmt::Display) -> CoreError {
    CoreError::Ipc(e.to_string())
}

fn read_line(reader: impl Read) -> Result<String> {
    let mut line = String::new();
    BufReader::new(reader.take(MAX_MESSAGE as u64))
        .read_line(&mut line)
        .map_err(ipc)?;
    Ok(line)
}

pub fn send(request: &Request) -> Result<Response> {
    let mut attempts = 0;
    let mut pipe = loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(PIPE_NAME) {
            Ok(f) => break f,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && attempts < 3 => {
                attempts += 1;
                let name = wide(PIPE_NAME);

                unsafe { WaitNamedPipeW(name.as_ptr(), 1000) };
            }
            Err(e) => return Err(ipc(e)),
        }
    };
    let mut msg = serde_json::to_string(request).map_err(ipc)?;
    msg.push('\n');
    pipe.write_all(msg.as_bytes()).map_err(ipc)?;
    serde_json::from_str(&read_line(&pipe)?).map_err(ipc)
}

fn create_instance(first: bool) -> Result<std::fs::File> {
    let name = wide(PIPE_NAME);
    let mut open_mode = PIPE_ACCESS_DUPLEX;
    if first {
        open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }

    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            4096,
            4096,
            0,
            std::ptr::null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(last_error("CreateNamedPipeW"));
    }

    Ok(unsafe { std::fs::File::from_raw_handle(handle.cast()) })
}

fn handle_client(mut pipe: std::fs::File, handler: &(dyn Fn(Request) -> Response + Send + Sync)) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    let line = read_line(&pipe)?;
    let response = match serde_json::from_str::<Request>(&line) {
        Ok(req) => handler(req),
        Err(e) => Response {
            ok: false,
            message: format!("petición no válida: {e}"),
            ..Response::default()
        },
    };
    let mut out = serde_json::to_string(&response).map_err(ipc)?;
    out.push('\n');
    pipe.write_all(out.as_bytes()).map_err(ipc)?;

    unsafe { FlushFileBuffers(pipe.as_raw_handle().cast()) };
    Ok(())
}

pub fn serve(handler: Arc<dyn Fn(Request) -> Response + Send + Sync>) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    let active = Arc::new(AtomicUsize::new(0));
    let mut pipe = create_instance(true)?;
    loop {
        let ok = unsafe { ConnectNamedPipe(pipe.as_raw_handle().cast(), std::ptr::null_mut()) };

        let connected = ok != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
        let client = std::mem::replace(&mut pipe, create_instance(false)?);
        if !connected || active.load(Ordering::SeqCst) >= MAX_CLIENTS {
            continue;
        }
        active.fetch_add(1, Ordering::SeqCst);
        let (handler, counter) = (handler.clone(), active.clone());
        let spawned = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
            let _ = handle_client(client, handler.as_ref());
            counter.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            active.fetch_sub(1, Ordering::SeqCst);
        }
    }
}
