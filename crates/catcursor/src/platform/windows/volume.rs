//! Polls the default output device's master level and mute state.

use super::logic::{level_changed, Level};
use anyhow::{Context, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

const POLL: Duration = Duration::from_millis(200);

pub struct VolumeWatch {
    changed: Arc<AtomicBool>,
    errors: Receiver<String>,
    /// Dropping it ends the thread.
    _stop: Sender<()>,
}

impl VolumeWatch {
    pub fn start() -> Result<Self> {
        let changed = Arc::new(AtomicBool::new(false));
        let out = changed.clone();
        let (error_tx, errors) = mpsc::channel();
        let (stop, stopped) = mpsc::channel();
        thread::Builder::new()
            .name("catcursor-volume".into())
            .spawn(move || run(&out, &error_tx, &stopped))
            .context("start the volume watcher")?;
        Ok(Self {
            changed,
            errors,
            _stop: stop,
        })
    }

    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }

    pub fn take_error(&self) -> Option<String> {
        self.errors.try_recv().ok()
    }
}

fn run(changed: &AtomicBool, errors: &Sender<String>, stopped: &Receiver<()>) {
    // A send fails only when the backend is gone, and then nobody needs it.
    let report = |err: anyhow::Error| {
        let _ = errors.send(format!("volume reactions: {err:#}"));
    };
    // SAFETY: balanced by CoUninitialize below, on this thread.
    if let Err(err) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        return report(anyhow::Error::new(err).context("initialize COM"));
    }
    // All COM objects live inside `watch`, so are released before CoUninitialize.
    if let Err(err) = watch(changed, stopped, &report) {
        report(err);
    }
    // SAFETY: pairs with the successful CoInitializeEx.
    unsafe { CoUninitialize() };
}

fn watch(
    changed: &AtomicBool,
    stopped: &Receiver<()>,
    report: &dyn Fn(anyhow::Error),
) -> Result<()> {
    // SAFETY: COM is initialized on this thread.
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .context("open the audio device list")?;
    let mut endpoint = Endpoint::default();
    let mut reported = None;
    loop {
        match endpoint.poll(&devices) {
            Ok(moved) => {
                if moved {
                    changed.store(true, Ordering::Relaxed);
                }
                reported = None;
            }
            Err(err) => {
                endpoint = Endpoint::default();
                let message = format!("{err:#}");
                if reported.as_ref() != Some(&message) {
                    reported = Some(message);
                    report(err);
                }
            }
        }
        if stopped.recv_timeout(POLL) != Err(RecvTimeoutError::Timeout) {
            return Ok(());
        }
    }
}

#[derive(Default)]
struct Endpoint {
    device: Option<(String, IAudioEndpointVolume)>,
    last: Option<Level>,
}

impl Endpoint {
    /// Whether the volume of the current default device changed.
    fn poll(&mut self, devices: &IMMDeviceEnumerator) -> Result<bool> {
        // SAFETY: plain COM calls; the id string is freed once copied.
        unsafe {
            let device = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .context("find the default output device")?;
            let raw = device.GetId().context("identify the output device")?;
            let id = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast_const().cast()));
            let id = id.context("read the output device id")?;
            if self.device.as_ref().is_none_or(|(known, _)| *known != id) {
                let volume = device
                    .Activate(CLSCTX_ALL, None)
                    .context("open the output device volume")?;
                self.device = Some((id, volume));
                // A different device is a new baseline, not a change.
                self.last = None;
            }
            let Some((_, volume)) = &self.device else {
                return Ok(false);
            };
            let now = Level {
                scalar: volume
                    .GetMasterVolumeLevelScalar()
                    .context("read the volume")?,
                muted: volume.GetMute().context("read the mute state")?.as_bool(),
            };
            let moved = level_changed(self.last, now);
            self.last = Some(now);
            Ok(moved)
        }
    }
}
