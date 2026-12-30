//! Drawing animations on a thread of their own: loading a model and reading frames back from
//! the GPU would stall the window.

use crate::model::ModelRenderer;
use anyhow::Result;
use catcursor_core::{render, Ball, CatBrain, Settings, State};
use eframe::egui::{ColorImage, Context};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

/// Previews are drawn at this overlay scale, to stay sharp when shown large.
const SCALE: f32 = 2.0;
/// The longest step the renderer is advanced by.
const STEP: f32 = 0.05;
/// Screen angle a model looks at: down and to the right, a three-quarter view.
const AIM: f32 = 1.1;

#[derive(Clone, PartialEq)]
pub struct Animation {
    /// Model id, or empty for the 2D cat.
    pub model: String,
    pub state: State,
    pub time: f32,
    pub settings: Settings,
}

pub enum Request {
    Animation(Box<Animation>),
    Thumbnail(String),
    /// The files of this model changed.
    Forget(String),
}

pub enum Reply {
    Animation(Result<ColorImage, String>),
    Thumbnail(String, Result<ColorImage, String>),
}

pub struct Preview {
    pub requests: Sender<Request>,
    pub replies: Receiver<Reply>,
}

impl Preview {
    pub fn spawn(context: Context) -> Result<Self> {
        let (requests, incoming) = mpsc::channel();
        let (outgoing, replies) = mpsc::channel();
        thread::Builder::new()
            .name("catcursor-preview".into())
            .spawn(move || work(incoming, outgoing, context))?;
        Ok(Self { requests, replies })
    }
}

#[derive(Default)]
struct Worker {
    /// Kept while the window is open, as loading takes a moment.
    models: HashMap<String, Result<ModelRenderer, String>>,
    shown: Option<Animation>,
}

fn work(requests: Receiver<Request>, replies: Sender<Reply>, context: Context) {
    let mut worker = Worker::default();
    for request in requests {
        let reply = match request {
            Request::Animation(animation) => {
                Reply::Animation(guard(|| worker.animation(*animation)))
            }
            Request::Thumbnail(model) => {
                let image = guard(|| worker.thumbnail(&model));
                Reply::Thumbnail(model, image)
            }
            Request::Forget(model) => {
                worker.models.remove(&model);
                worker.shown = None;
                continue;
            }
        };
        if replies.send(reply).is_err() {
            break;
        }
        context.request_repaint();
    }
}

/// GPU drivers may panic; the window has to outlive that.
fn guard(draw: impl FnOnce() -> Result<ColorImage, String>) -> Result<ColorImage, String> {
    catch_unwind(AssertUnwindSafe(draw))
        .unwrap_or_else(|_| Err("the renderer crashed; see the terminal".into()))
}

fn image(pixmap: tiny_skia::Pixmap) -> ColorImage {
    ColorImage::from_rgba_premultiplied(
        [pixmap.width() as usize, pixmap.height() as usize],
        pixmap.data(),
    )
}

/// Scroll states roll a model into a ball for one turn, as one notch does.
fn ball(animation: &Animation, time: f32) -> Option<Ball> {
    let direction = match animation.state {
        State::ScrollUp => -1.0,
        State::ScrollDown => 1.0,
        _ => return None,
    };
    let scroll = &animation.settings.scroll;
    scroll.ball.then(|| Ball {
        curl: (time / 0.12).min(1.0),
        angle: direction * (time * scroll.turns_per_second).min(1.0) * TAU,
    })
}

impl Worker {
    fn model(&mut self, id: &str) -> Result<&mut ModelRenderer, String> {
        self.models
            .entry(id.to_owned())
            .or_insert_with(|| ModelRenderer::load(id).map_err(|error| format!("{error:#}")))
            .as_mut()
            .map_err(|error| error.clone())
    }

    fn animation(&mut self, animation: Animation) -> Result<ColorImage, String> {
        let shown = self.shown.take();
        let (state, time) = (animation.state, animation.time);
        if matches!(animation.model.as_str(), "" | "none") {
            let frame = CatBrain::preview(&animation.settings, state, time);
            return Ok(image(render(&frame, SCALE)));
        }
        // Carry on from the last picture if this one is a little later, else replay.
        let from = shown
            .filter(|shown| {
                shown.model == animation.model
                    && shown.state == state
                    && shown.settings == animation.settings
                    && (0.0..0.5).contains(&(time - shown.time))
            })
            .map(|shown| shown.time);
        let renderer = self.model(&animation.model)?;
        renderer.configure(&animation.settings);
        if from.is_none() {
            renderer.restart();
        }
        let (mut at, mut next) = match from {
            Some(from) => (from, (from + STEP).min(time)),
            None => (0.0, 0.0),
        };
        loop {
            let step = next - at;
            at = next;
            let mut frame = CatBrain::preview(&animation.settings, state, at);
            frame.aim = Some(AIM);
            frame.ball = ball(&animation, at);
            let pixmap = renderer
                .render(&frame, SCALE, step)
                .map_err(|error| format!("{error:#}"))?;
            if at >= time {
                self.shown = Some(animation);
                return Ok(image(pixmap));
            }
            next = (at + STEP).min(time);
        }
    }

    fn thumbnail(&mut self, model: &str) -> Result<ColorImage, String> {
        self.shown = None;
        let settings = Settings::default();
        let mut frame = CatBrain::preview(&settings, State::Idle, 0.0);
        if model.is_empty() {
            return Ok(image(render(&frame, 1.0)));
        }
        let renderer = self.model(model)?;
        renderer.configure(&settings);
        renderer.restart();
        frame.aim = Some(AIM);
        renderer
            .render(&frame, 1.0, 0.0)
            .map(image)
            .map_err(|error| format!("{error:#}"))
    }
}
