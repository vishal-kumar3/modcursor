//! The General tab: the model, size, sound, autostart and model import.

use super::models::{self, Entry, Import};
use super::preview::Request;
use eframe::egui::{self, ColorImage, Slider, SliderClamping, TextureHandle, TextureOptions};
use modcursor_core::Settings;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

#[derive(Default)]
pub struct General {
    models: Vec<Entry>,
    models_error: Option<String>,
    thumbnails: HashMap<String, Option<Result<TextureHandle, String>>>,
    /// `None` until asked.
    autostart: Option<Result<bool, String>>,
    source: String,
    message: Option<Result<String, String>>,
    /// The source folder whose model would replace an installed one.
    replace: Option<(PathBuf, String)>,
}

fn autostart_state() -> Result<bool, String> {
    crate::autostart::enabled().map_err(|error| format!("{error:#}"))
}

impl General {
    pub fn reload_models(&mut self) {
        match models::list() {
            Ok(models) => {
                self.models = models;
                self.models_error = None;
            }
            Err(error) => self.models_error = Some(format!("{error:#}")),
        }
    }

    pub fn thumbnail(
        &mut self,
        context: &egui::Context,
        model: String,
        result: Result<ColorImage, String>,
    ) {
        let texture = result.map(|image| {
            context.load_texture(format!("thumb-{model}"), image, TextureOptions::LINEAR)
        });
        self.thumbnails.insert(model, Some(texture));
    }

    pub fn dropped(&mut self, folder: PathBuf) {
        self.source = folder.display().to_string();
        self.message = None;
        self.replace = None;
    }

    fn card(
        &mut self,
        ui: &mut egui::Ui,
        settings: &mut Settings,
        requests: &Sender<Request>,
        id: &str,
        name: &str,
    ) {
        let thumbnail = self.thumbnails.entry(id.to_owned()).or_insert_with(|| {
            // Stays loading if the preview thread is gone.
            let _ = requests.send(Request::Thumbnail(id.to_owned()));
            None
        });
        let selected = settings.model == id || (id.is_empty() && settings.model == "none");
        ui.vertical(|ui| {
            ui.set_width(130.0);
            let size = egui::vec2(120.0, 120.0);
            let response = match thumbnail {
                Some(Ok(texture)) => ui.add(
                    egui::Button::image(egui::Image::new(&*texture).fit_to_exact_size(size))
                        .selected(selected),
                ),
                Some(Err(error)) => ui
                    .add_sized(size, egui::Button::new("no preview").selected(selected))
                    .on_hover_text(error.as_str()),
                None => ui.add_sized(size, egui::Button::new("loading…").selected(selected)),
            };
            let label = ui.radio(selected, name);
            if response.clicked() || label.clicked() {
                settings.model = id.to_owned();
            }
        });
    }

    fn picker(&mut self, ui: &mut egui::Ui, settings: &mut Settings, requests: &Sender<Request>) {
        ui.heading("Pet");
        let entries = self.models.clone();
        ui.horizontal_wrapped(|ui| {
            self.card(ui, settings, requests, "", "2D cat");
            for entry in &entries {
                ui.scope(|ui| self.card(ui, settings, requests, &entry.id, &entry.name))
                    .response
                    .on_hover_text(entry.directory.display().to_string());
            }
        });
        let known = matches!(settings.model.as_str(), "" | "none")
            || entries.iter().any(|entry| entry.id == settings.model);
        if !known {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("model '{}' is not installed", settings.model),
            );
        }
        if let Some(error) = &self.models_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }

    fn import(&mut self, ui: &mut egui::Ui, requests: &Sender<Request>) {
        ui.heading("Import a model");
        ui.weak("Type or drop a folder holding manifest.json and its GLB.");
        if std::env::var_os("MODCURSOR_MODELS_DIR").is_some() {
            ui.weak("MODCURSOR_MODELS_DIR is set: imported models are not searched.");
        }
        let mut replace = false;
        let mut start = false;
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.source)
                    .hint_text("/path/to/model-folder")
                    .desired_width((ui.available_width() - 90.0).max(120.0)),
            );
            if edit.changed() {
                self.replace = None;
            }
            let entered = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let button =
                ui.add_enabled(!self.source.trim().is_empty(), egui::Button::new("Import"));
            start = button.clicked() || (entered && !self.source.trim().is_empty());
        });
        if let Some((_, id)) = &self.replace {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("A model '{id}' is already imported."),
                );
                replace = ui.button("Replace it").clicked();
            });
        }
        if start || replace {
            let source = match &self.replace {
                Some((source, _)) if replace => source.clone(),
                _ => PathBuf::from(self.source.trim()),
            };
            self.replace = None;
            self.message = None;
            match models::import(&source, replace) {
                Ok(Import::Done(id)) => {
                    self.thumbnails.remove(&id);
                    let _ = requests.send(Request::Forget(id.clone()));
                    self.reload_models();
                    self.message = Some(Ok(format!(
                        "imported '{id}'; it takes precedence over a bundled model of that name"
                    )));
                }
                Ok(Import::Exists(id)) => self.replace = Some((source, id)),
                Err(error) => self.message = Some(Err(format!("{error:#}"))),
            }
        }
        match &self.message {
            Some(Ok(message)) => {
                ui.label(message);
            }
            Some(Err(error)) => {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            None => {}
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, settings: &mut Settings, requests: &Sender<Request>) {
        self.picker(ui, settings, requests);
        ui.add_space(10.0);
        ui.heading("Look and sound");
        egui::Grid::new("general").num_columns(2).show(ui, |ui| {
            let label = ui.label("Size");
            ui.add(
                Slider::new(&mut settings.scale, 0.5..=3.0)
                    .clamping(SliderClamping::Edits)
                    .max_decimals(2)
                    .suffix("×"),
            )
            .labelled_by(label.id);
            ui.end_row();
            ui.label("Sound");
            ui.checkbox(&mut settings.sound, "Play sounds");
            ui.end_row();
            let label = ui.label("Volume");
            ui.add_enabled(
                settings.sound,
                Slider::new(&mut settings.sound_volume, 0.0..=1.0)
                    .clamping(SliderClamping::Edits)
                    .max_decimals(2),
            )
            .labelled_by(label.id);
            ui.end_row();
            ui.label("Pointer");
            ui.checkbox(
                &mut settings.replace_cursor,
                "Hide the system pointer: the pet is the cursor",
            );
            ui.end_row();
            ui.label("Start at login");
            self.autostart(ui);
            ui.end_row();
        });
        ui.weak("Command line flags given to the running cat win over these.");
        ui.add_space(10.0);
        self.import(ui, requests);
    }

    fn autostart(&mut self, ui: &mut egui::Ui) {
        let state = self.autostart.get_or_insert_with(autostart_state);
        let mut on = *state.as_ref().unwrap_or(&false);
        let mut changed = false;
        ui.vertical(|ui| {
            changed = ui
                .add_enabled(
                    state.is_ok(),
                    egui::Checkbox::new(&mut on, "Start modcursor when I log in"),
                )
                .on_hover_text("Applied at once, not part of the config file.")
                .changed();
            if let Err(error) = state {
                ui.colored_label(ui.visuals().error_fg_color, error.as_str());
            }
        });
        if changed {
            let action = if on { "enable" } else { "disable" };
            *state = crate::autostart::set(action.into())
                .map_err(|error| format!("{error:#}"))
                .and_then(|()| autostart_state());
        }
    }
}
