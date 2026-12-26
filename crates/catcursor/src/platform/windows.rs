use super::{Platform, PointerSample, SessionInfo};
use anyhow::{bail, Result};

pub fn open(_backend: &str) -> Result<Box<dyn Platform>> {
    Ok(Box::new(WindowsStub))
}

struct WindowsStub;

impl Platform for WindowsStub {
    fn poll(&mut self) -> Result<PointerSample> {
        bail!("Windows backend is a stub. See ARCHITECTURE.md for the roadmap (GetCursorPos, layered window, IAudioEndpointVolumeCallback, named pipe).")
    }
    fn set_cursor_hidden(&mut self, _hidden: bool) -> Result<()> {
        bail!("Windows cursor hide is not implemented yet")
    }
    fn after_present(
        &mut self,
        _window_xid: Option<u32>,
        _rgba: &[u8],
        _w: u32,
        _h: u32,
    ) -> Result<()> {
        Ok(())
    }
    fn take_volume_changed(&mut self) -> bool {
        false
    }
    fn info(&self) -> SessionInfo {
        SessionInfo {
            backend: "windows-stub".into(),
            detail: "compiling stub only".into(),
        }
    }
}
