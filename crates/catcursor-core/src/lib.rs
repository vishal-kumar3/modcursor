//! OS-free cat personality, drawing, and sound synthesis.

pub mod brain;
pub mod draw;
pub mod sound;

pub use brain::{Buttons, CatBrain, ExternalEvent, Frame, Input, SoundCue, State};
pub use draw::{render, render_icon, CANVAS};
