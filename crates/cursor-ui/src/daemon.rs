use cursor_core::ipc::{self, Request, Response};
use cursor_core::win::cursors;
use std::time::Duration;

fn spawn() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    std::process::Command::new(exe.with_file_name("cursor-daemon.exe"))
        .arg("--minimized")
        .spawn()?;
    Ok(())
}

pub fn request(request: &Request) -> Result<Response, String> {
    let response = ipc::send(request).or_else(|_| {
        spawn().map_err(|e| format!("no se pudo lanzar cursor-daemon.exe: {e}"))?;
        let mut last = String::new();
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(100));
            match ipc::send(request) {
                Ok(r) => return Ok(r),
                Err(e) => last = e.to_string(),
            }
        }
        Err(last)
    })?;
    if response.ok {
        Ok(response)
    } else {
        Err(response.message)
    }
}

pub fn restore() -> Result<Response, String> {
    request(&Request::RestoreDefault).or_else(|_| {
        cursors::restore_defaults()
            .map(|()| Response {
                ok: true,
                ..Response::default()
            })
            .map_err(|e| e.to_string())
    })
}
