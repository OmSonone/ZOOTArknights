//! Custom `zoot://` URL scheme registration and single-instance IPC bridge.

use directories::ProjectDirs;
use eframe::egui;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum IpcEvent {
    OpenUrl(String),
    Focus,
}

fn ipc_port_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "zoot", "ZOOTArknights")
        .map(|dirs| dirs.data_local_dir().join("ipc.port"))
}

/// If another ZOOT instance is already listening, forward the deep-link URL (or focus
/// request) and return `true` so this process can exit immediately.
pub fn try_forward_to_existing(deep_link_url: Option<&str>) -> bool {
    let Some(path) = ipc_port_path() else {
        return false;
    };
    let Ok(text) = fs::read_to_string(&path) else {
        return false;
    };
    let Ok(port) = text.trim().parse::<u16>() else {
        return false;
    };

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(350)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    let msg = match deep_link_url {
        Some(url) => format!("URL {}\n", url.trim()),
        None => "FOCUS\n".to_string(),
    };
    if stream.write_all(msg.as_bytes()).is_err() {
        return false;
    }
    let _ = stream.flush();

    let mut reader = BufReader::new(stream);
    let mut ack = String::new();
    reader.read_line(&mut ack).is_ok() && ack.trim() == "OK"
}

/// Ensures `HKCU\Software\Classes\zoot` points to the current executable on Windows.
pub fn register_windows_url_protocol() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let exe_str = exe.to_string_lossy();
        let command = format!("\"{exe_str}\" \"%1\"");
        let icon = format!("\"{exe_str}\",0");

        let commands: [&[&str]; 4] = [
            &[
                "add",
                r"HKCU\Software\Classes\zoot",
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                "URL:ZOOT Protocol",
                "/f",
            ],
            &[
                "add",
                r"HKCU\Software\Classes\zoot",
                "/v",
                "URL Protocol",
                "/t",
                "REG_SZ",
                "/d",
                "",
                "/f",
            ],
            &[
                "add",
                r"HKCU\Software\Classes\zoot\DefaultIcon",
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &icon,
                "/f",
            ],
            &[
                "add",
                r"HKCU\Software\Classes\zoot\shell\open\command",
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &command,
                "/f",
            ],
        ];

        for args in commands {
            let _ = std::process::Command::new("reg.exe")
                .args(args)
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
    }
}

pub struct IpcServer {
    port_path: Option<PathBuf>,
    stop: Arc<AtomicBool>,
}

impl IpcServer {
    pub fn start(tx: mpsc::Sender<IpcEvent>, ctx: egui::Context) -> Option<Self> {
        let port_path = ipc_port_path()?;
        if let Some(parent) = port_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).ok()?;
        let port = listener.local_addr().ok()?.port();
        listener.set_nonblocking(true).ok()?;

        fs::write(&port_path, port.to_string()).ok()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        std::thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

                        let mut line = String::new();
                        let read_ok = {
                            let mut reader = BufReader::new(&mut stream);
                            reader.read_line(&mut line).is_ok()
                        };
                        if read_ok {
                            let trimmed = line.trim();
                            if let Some(url) = trimmed.strip_prefix("URL ")
                                && url.starts_with("zoot://")
                            {
                                let _ = tx.send(IpcEvent::OpenUrl(url.to_string()));
                                ctx.request_repaint();
                            } else if trimmed == "FOCUS" {
                                let _ = tx.send(IpcEvent::Focus);
                                ctx.request_repaint();
                            }
                            let _ = stream.write_all(b"OK\n");
                            let _ = stream.flush();
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(80));
                    }
                    Err(_) => break,
                }
            }
        });

        Some(Self {
            port_path: Some(port_path),
            stop,
        })
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(p) = self.port_path.take() {
            let _ = fs::remove_file(p);
        }
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}
