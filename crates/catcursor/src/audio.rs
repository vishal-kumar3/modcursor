use anyhow::Result;
use catcursor_core::sound::wav_for;
use catcursor_core::SoundCue;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink};
use std::io::Cursor;

pub struct Audio {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
}

impl Audio {
    pub fn new() -> Self {
        match OutputStream::try_default() {
            Ok((stream, handle)) => Self {
                _stream: Some(stream),
                handle: Some(handle),
            },
            Err(err) => {
                eprintln!("catcursor: audio output unavailable ({err}); continuing muted");
                Self {
                    _stream: None,
                    handle: None,
                }
            }
        }
    }

    pub fn play(&self, cue: SoundCue, volume: f32) {
        let Some(handle) = &self.handle else { return };
        let wav = wav_for(cue);
        let Ok(sink) = Sink::try_new(handle) else {
            return;
        };
        sink.set_volume(volume);
        if let Ok(dec) = Decoder::new_wav(Cursor::new(wav)) {
            sink.append(dec);
            sink.detach();
        }
    }
}

#[allow(dead_code)]
pub fn ping() -> Result<()> {
    Ok(())
}
