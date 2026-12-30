use crate::cli::parse_scale;
use anyhow::{anyhow, bail, Context, Result};
use catcursor_core::ExternalEvent;
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::ListenerOptions;
#[cfg(unix)]
use interprocess::local_socket::{GenericFilePath, ToFsName};
#[cfg(windows)]
use interprocess::local_socket::{GenericNamespaced, ToNsName};
use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

pub fn socket_label() -> String {
    #[cfg(unix)]
    {
        match std::env::var("XDG_RUNTIME_DIR") {
            Ok(dir) => format!("{dir}/catcursor.sock"),
            // /tmp is shared, so keep one socket per user.
            Err(_) => format!("/tmp/catcursor-{}.sock", unsafe { libc::getuid() }),
        }
    }
    #[cfg(windows)]
    {
        format!(r"\\.\pipe\{}", pipe_name())
    }
}

/// Pipe names are shared by every user of the machine, so keep one per user.
#[cfg(windows)]
fn pipe_name() -> String {
    match std::env::var("USERNAME") {
        Ok(user) => format!("catcursor-{user}"),
        Err(_) => "catcursor".into(),
    }
}

pub fn name() -> Result<interprocess::local_socket::Name<'static>> {
    #[cfg(unix)]
    {
        let path = socket_label();
        Ok(path.to_fs_name::<GenericFilePath>()?.into_owned())
    }
    #[cfg(windows)]
    {
        Ok(pipe_name().to_ns_name::<GenericNamespaced>()?.into_owned())
    }
}

pub fn spawn_server() -> Result<Receiver<IpcRequest>> {
    let (tx, rx) = mpsc::channel();
    if interprocess::local_socket::Stream::connect(name()?).is_ok() {
        bail!(
            "another catcursor is already running (socket {})",
            socket_label()
        );
    }
    // Nothing answered, so any socket file left behind is stale.
    #[cfg(unix)]
    let _ = std::fs::remove_file(socket_label());
    let listener = ListenerOptions::new()
        .name(name()?)
        .create_sync()
        .context("bind catcursor control socket")?;
    thread::Builder::new()
        .name("catcursor-ipc".into())
        .spawn(move || serve(listener, tx))?;
    Ok(rx)
}

/// Remove the socket file. Only the instance that owns the server may call this.
pub fn remove_socket() {
    #[cfg(unix)]
    let _ = std::fs::remove_file(socket_label());
}

pub struct IpcRequest {
    pub line: String,
    pub reply: Sender<String>,
}

fn serve(listener: interprocess::local_socket::Listener, tx: Sender<IpcRequest>) {
    for conn in listener.incoming() {
        let mut conn = match conn {
            Ok(conn) => conn,
            Err(error) => {
                eprintln!("catcursor: control connection failed: {error}");
                // A lasting failure must not spin.
                thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        let mut reader = BufReader::new(&mut conn);
        let mut line = String::new();
        // An empty read is another instance probing whether we are alive.
        if matches!(reader.read_line(&mut line), Ok(0) | Err(_)) {
            continue;
        }
        let (rtx, rrx) = mpsc::channel();
        if tx
            .send(IpcRequest {
                line: line.trim().to_string(),
                reply: rtx,
            })
            .is_err()
        {
            break;
        }
        let reply = rrx
            .recv_timeout(Duration::from_secs(2))
            .unwrap_or_else(|_| "error timeout".into());
        let _ = writeln!(conn, "{reply}");
    }
}

pub fn client_send(line: &str) -> Result<()> {
    let mut stream =
        interprocess::local_socket::Stream::connect(name()?).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => {
                anyhow!("overlay is not running ({e})")
            }
            _ => anyhow!("cannot reach the overlay at {} ({e})", socket_label()),
        })?;
    writeln!(stream, "{line}")?;
    let mut reader = BufReader::new(stream);
    let mut reply = String::new();
    reader.read_line(&mut reply)?;
    print!("{reply}");
    if reply.starts_with("error") {
        std::process::exit(1);
    }
    Ok(())
}

pub fn parse_line(line: &str) -> Result<ExternalEvent, String> {
    let mut parts = line.split_whitespace();
    let command = parts.next().ok_or("empty command")?;
    Ok(match command {
        "react" => {
            let event = parts.next().unwrap_or("meow");
            match parts.next() {
                Some(code) if event == "nonzero-exit" => ExternalEvent::Failed(
                    code.parse()
                        .map_err(|_| format!("invalid exit code '{code}'"))?,
                ),
                _ => ExternalEvent::React(event.into()),
            }
        }
        "pause" => ExternalEvent::Pause,
        "resume" => ExternalEvent::Resume,
        "toggle" => ExternalEvent::TogglePause,
        "quit" => ExternalEvent::Quit,
        "sound" => match parts.next() {
            Some("on" | "1" | "true") => ExternalEvent::Sound(true),
            Some("off" | "0" | "false") => ExternalEvent::Sound(false),
            other => {
                return Err(format!(
                    "invalid sound value '{}' (expected on or off)",
                    other.unwrap_or("")
                ))
            }
        },
        "scale" => ExternalEvent::Scale(parse_scale(parts.next().unwrap_or(""))?),
        other => ExternalEvent::React(other.into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_values_are_rejected() {
        for line in [
            "",
            "sound",
            "sound loud",
            "scale",
            "scale big",
            "scale 9",
            "scale nan",
            "react nonzero-exit oops",
        ] {
            assert!(parse_line(line).is_err(), "{line:?} should be rejected");
        }
        assert!(matches!(
            parse_line("react nonzero-exit 2"),
            Ok(ExternalEvent::Failed(2))
        ));
        assert!(matches!(
            parse_line("sound off"),
            Ok(ExternalEvent::Sound(false))
        ));
        assert!(matches!(
            parse_line("scale 1.5"),
            Ok(ExternalEvent::Scale(s)) if s == 1.5
        ));
    }
}
