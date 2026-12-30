//! Talking to the running overlay. `ipc::client_send` prints and exits the process on an
//! error reply, so the window has its own client, on a thread so a stuck overlay cannot
//! freeze it.

use anyhow::{Context as _, Result};
use eframe::egui::Context;
use interprocess::local_socket::{prelude::*, Stream};
use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

const STATUS_EVERY: Duration = Duration::from_millis(1500);

pub enum Update {
    /// The reply to `status`, or why there is none.
    Status(Result<String, String>),
    /// What came of a command the user asked for.
    Sent(Result<String, String>),
}

pub struct Remote {
    pub commands: Sender<String>,
    pub updates: Receiver<Update>,
}

fn send(line: &str) -> Result<String> {
    let mut stream = Stream::connect(crate::ipc::name()?).context("the overlay is not running")?;
    writeln!(stream, "{line}")?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    Ok(reply.trim().to_owned())
}

fn ask(line: &str) -> Result<String, String> {
    match send(line) {
        Ok(reply) if reply.starts_with("ok") => Ok(reply),
        Ok(reply) => Err(format!("the overlay answered '{reply}'")),
        Err(error) => Err(format!("{error:#}")),
    }
}

impl Remote {
    pub fn spawn(context: Context) -> Result<Self> {
        let (commands, incoming) = mpsc::channel::<String>();
        let (outgoing, updates) = mpsc::channel();
        thread::Builder::new()
            .name("catcursor-remote".into())
            .spawn(move || {
                let mut last = None;
                loop {
                    let status = ask("status");
                    if last.as_ref() != Some(&status) {
                        last = Some(status.clone());
                        if outgoing.send(Update::Status(status)).is_err() {
                            break;
                        }
                        context.request_repaint();
                    }
                    match incoming.recv_timeout(STATUS_EVERY) {
                        Ok(line) => {
                            let result = ask(&line).map(|_| format!("sent '{line}'"));
                            if outgoing.send(Update::Sent(result)).is_err() {
                                break;
                            }
                            context.request_repaint();
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;
        Ok(Self { commands, updates })
    }
}
