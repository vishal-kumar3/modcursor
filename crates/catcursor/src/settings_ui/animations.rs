//! The Animations tab: per-animation settings and a live preview.

use super::preview::{Animation, Request};
use catcursor_core::settings::NONE;
use catcursor_core::{Settings, SoundCue, State};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Preview length of the animations that last as long as their cause does.
const LASTING: f32 = 3.0;

pub struct Animations {
    search: String,
    selected: State,
    time: f32,
    playing: bool,
    speed: f32,
    /// What was last asked of the preview thread, and whether it has answered.
    asked: Option<Animation>,
    waiting: bool,
    texture: Option<TextureHandle>,
    error: Option<String>,
}

impl Default for Animations {
    fn default() -> Self {
        Self {
            search: String::new(),
            selected: State::Idle,
            time: 0.0,
            playing: true,
            speed: 1.0,
            asked: None,
            waiting: false,
            texture: None,
            error: None,
        }
    }
}

fn matches(state: State, search: &str) -> bool {
    let search = search.trim().to_lowercase().replace(' ', "_");
    state.as_str().contains(&search)
}

impl Animations {
    pub fn select(&mut self, state: State) {
        self.selected = state;
        self.time = 0.0;
        self.playing = true;
    }

    pub fn answered(&mut self, context: &egui::Context, result: Result<ColorImage, String>) {
        self.waiting = false;
        match result {
            Ok(image) => {
                self.error = None;
                match &mut self.texture {
                    Some(texture) => texture.set(image, TextureOptions::LINEAR),
                    None => {
                        self.texture =
                            Some(context.load_texture("preview", image, TextureOptions::LINEAR))
                    }
                }
            }
            Err(error) => {
                self.error = Some(error);
                self.texture = None;
            }
        }
    }

    /// Draw the preview again even though nothing about the request changed.
    pub fn refresh(&mut self) {
        self.asked = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, settings: &mut Settings, requests: &Sender<Request>) {
        egui::SidePanel::right("preview-panel")
            .default_width(300.0)
            .width_range(200.0..=520.0)
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.preview(ui, settings, requests));
            });
        egui::CentralPanel::default().show_inside(ui, |ui| self.table(ui, settings));
    }

    fn preview(&mut self, ui: &mut egui::Ui, settings: &Settings, requests: &Sender<Request>) {
        let length = settings.duration(self.selected).unwrap_or(LASTING);
        if self.playing {
            let step = ui.input(|input| input.stable_dt).min(0.1);
            self.time += step * self.speed;
            if self.time > length {
                self.time = 0.0;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        ui.heading(self.selected.as_str());
        ui.weak(match settings.model.as_str() {
            "" | "none" => "2D cat".to_owned(),
            model => format!("model {model}"),
        });
        let side = ui.available_width().min(360.0);
        if let Some(texture) = &self.texture {
            ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(side, side)));
        } else if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, format!("No preview: {error}"));
        } else {
            ui.add(egui::Spinner::new().size(32.0));
        }
        ui.horizontal(|ui| {
            if ui
                .button(if self.playing { "Pause" } else { "Play" })
                .clicked()
            {
                self.playing = !self.playing;
            }
            if ui.button("Replay").clicked() {
                self.time = 0.0;
                self.playing = true;
                self.asked = None;
            }
        });
        // The slider rounds what it shows, which must not count as scrubbing.
        let shown = (self.time * 100.0).round() / 100.0;
        let mut scrubbed = shown;
        let scrub = egui::Slider::new(&mut scrubbed, 0.0..=length)
            .text("time")
            .suffix(" s")
            .fixed_decimals(2);
        ui.add(scrub);
        if (scrubbed - shown).abs() > 0.005 {
            self.time = scrubbed;
            self.playing = false;
        }
        ui.add(egui::Slider::new(&mut self.speed, 0.1..=2.0).text("speed"));

        let wanted = Animation {
            model: settings.model.clone(),
            state: self.selected,
            time: self.time.min(length),
            settings: settings.clone(),
        };
        if !self.waiting && self.asked.as_ref() != Some(&wanted) {
            self.waiting = requests
                .send(Request::Animation(Box::new(wanted.clone())))
                .is_ok();
            if self.waiting {
                self.asked = Some(wanted);
            } else {
                self.error = Some("the preview thread has stopped".into());
                self.texture = None;
            }
        }
    }

    fn table(&mut self, ui: &mut egui::Ui, settings: &mut Settings) {
        ui.horizontal(|ui| {
            let label = ui.label("Search");
            ui.text_edit_singleline(&mut self.search)
                .labelled_by(label.id);
        });
        ui.weak("Effects are the small 2D drawings over a 3D model.");
        let shown: Vec<State> = State::ALL
            .into_iter()
            .filter(|&state| matches(state, &self.search))
            .collect();
        // Arrow keys move the selection while no control has the focus.
        if ui.memory(|memory| memory.focused().is_none()) {
            let (up, down) = ui.input(|input| {
                (
                    input.key_pressed(egui::Key::ArrowUp),
                    input.key_pressed(egui::Key::ArrowDown),
                )
            });
            let at = shown.iter().position(|&state| state == self.selected);
            let next = match at {
                Some(at) if up => shown.get(at.saturating_sub(1)),
                Some(at) if down => shown.get(at + 1),
                _ => None,
            };
            if let Some(&next) = next {
                self.select(next);
            }
        }
        let defaults = Settings::default();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("animations")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    for title in ["Animation", "Duration", "Sound", "Effects"] {
                        ui.strong(title);
                    }
                    ui.end_row();
                    for state in shown {
                        if ui
                            .selectable_label(self.selected == state, state.as_str())
                            .clicked()
                        {
                            self.select(state);
                        }
                        duration(ui, settings, &defaults, state);
                        sound(ui, settings, &defaults, state);
                        effects(ui, settings, state);
                        ui.end_row();
                    }
                });
        });
    }
}

fn duration(ui: &mut egui::Ui, settings: &mut Settings, defaults: &Settings, state: State) {
    let Some(default) = defaults.duration(state) else {
        ui.weak("—")
            .on_hover_text("Lasts as long as its cause does.");
        return;
    };
    ui.horizontal(|ui| {
        let mut seconds = settings.duration(state).unwrap_or(default);
        let drag = egui::DragValue::new(&mut seconds)
            .range(0.05..=60.0)
            .clamp_existing_to_range(false)
            .speed(0.02)
            .max_decimals(2)
            .suffix(" s");
        if ui.add(drag).changed() {
            settings.durations.insert(state.as_str().into(), seconds);
        }
        let overridden = settings.durations.contains_key(state.as_str());
        if ui
            .add_enabled(overridden, egui::Button::new("↺").small())
            .on_hover_text(format!("Built in: {default} s"))
            .clicked()
        {
            settings.durations.remove(state.as_str());
        }
    });
}

fn sound(ui: &mut egui::Ui, settings: &mut Settings, defaults: &Settings, state: State) {
    let built_in = defaults.sound_for(state).map_or(NONE, SoundCue::as_str);
    let default_text = format!("default ({built_in})");
    let current = settings.sounds.get(state.as_str()).cloned();
    let mut chosen = current.clone();
    egui::ComboBox::from_id_salt(("sound", state.as_str()))
        .width(150.0)
        .selected_text(current.as_deref().unwrap_or(&default_text))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut chosen, None, &default_text);
            for name in std::iter::once(NONE).chain(SoundCue::ALL.map(SoundCue::as_str)) {
                ui.selectable_value(&mut chosen, Some(name.to_owned()), name);
            }
        });
    if chosen != current {
        match chosen {
            Some(name) => settings.sounds.insert(state.as_str().into(), name),
            None => settings.sounds.remove(state.as_str()),
        };
    }
}

fn effects(ui: &mut egui::Ui, settings: &mut Settings, state: State) {
    let mut on = settings.effects_enabled(state);
    if ui.checkbox(&mut on, "").changed() {
        if on {
            settings.effects.remove(state.as_str());
        } else {
            settings.effects.insert(state.as_str().into(), false);
        }
    }
}
