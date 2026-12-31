//! OS-free cat personality, drawing, and sound synthesis.

pub mod brain;
mod companion;
pub mod draw;
pub mod settings;
mod shake;
pub mod sound;

pub use brain::{Ball, Buttons, CatBrain, ExternalEvent, Frame, Input, SoundCue, State, Strike};
pub use companion::Rect;
pub use draw::{render, render_icon, CANVAS};
pub use settings::Settings;
