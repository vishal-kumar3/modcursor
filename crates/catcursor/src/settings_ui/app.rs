//! The window: tabs, the save bar and keeping up with the file on disk.

use super::animations::Animations;
use super::general::General;
use super::preview::{Preview, Reply};
use super::remote::{Remote, Update};
use super::store::{Saved, Store};
use super::{behaviour, events};
use anyhow::Result;
use catcursor_core::Settings;
use eframe::egui::{self, Key, Modifiers, ViewportCommand};
use std::time::{Duration, Instant};

const CHECK_DISK_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    General,
    Behaviour,
    Events,
    Animations,
}

const TABS: [(Tab, &str, Key); 4] = [
    (Tab::General, "General", Key::Num1),
    (Tab::Behaviour, "Behaviour", Key::Num2),
    (Tab::Events, "Events", Key::Num3),
    (Tab::Animations, "Animations", Key::Num4),
];

enum Action {
    Save { overwrite: bool },
    Revert,
    Defaults,
}

pub struct App {
    store: Store,
    /// What the file holds, and the edited copy.
    saved: Settings,
    draft: Settings,
    load_error: Option<String>,
    /// `draft.custom` as rows, so that renaming does not reorder them.
    custom: Vec<(String, String)>,
    exit_codes: String,
    exit_codes_error: Option<String>,
    tab: Tab,
    general: General,
    animations: Animations,
    preview: Preview,
    remote: Remote,
    status: Option<Result<String, String>>,
    message: Option<Result<String, String>>,
    conflict: bool,
    disk_checked: Instant,
    closing: bool,
    close_confirmed: bool,
}

fn rows(settings: &Settings) -> Vec<(String, String)> {
    settings.custom.clone().into_iter().collect()
}

fn codes_text(settings: &Settings) -> String {
    let codes = &settings.terminal.ignore_exit_codes;
    codes
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn parse_codes(text: &str) -> Result<Vec<i32>, String> {
    text.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.parse()
                .map_err(|_| format!("terminal.ignore_exit_codes: '{part}' is not an exit code"))
        })
        .collect()
}

impl App {
    pub fn new(context: &egui::Context, store: Store) -> Result<Self> {
        let mut app = Self {
            store,
            saved: Settings::default(),
            draft: Settings::default(),
            load_error: None,
            custom: Vec::new(),
            exit_codes: String::new(),
            exit_codes_error: None,
            tab: Tab::General,
            general: General::default(),
            animations: Animations::default(),
            preview: Preview::spawn(context.clone())?,
            remote: Remote::spawn(context.clone())?,
            status: None,
            message: None,
            conflict: false,
            disk_checked: Instant::now(),
            closing: false,
            close_confirmed: false,
        };
        app.general.reload_models();
        app.load();
        Ok(app)
    }

    fn load(&mut self) {
        match self.store.load() {
            Ok(settings) => {
                self.saved = settings;
                self.load_error = None;
            }
            Err(error) => {
                self.saved = Settings::default();
                self.load_error = Some(format!("{error:#}"));
            }
        }
        self.conflict = false;
        self.edit(self.saved.clone());
    }

    fn edit(&mut self, settings: Settings) {
        self.custom = rows(&settings);
        self.exit_codes = codes_text(&settings);
        self.exit_codes_error = None;
        self.draft = settings;
    }

    fn problem(&self) -> Option<String> {
        events::custom_problem(&self.custom)
            .or_else(|| self.exit_codes_error.clone())
            .or_else(|| self.draft.validate().err())
    }

    fn dirty(&self) -> bool {
        self.draft != self.saved
            || self.exit_codes_error.is_some()
            || events::custom_problem(&self.custom).is_some()
    }

    fn can_save(&self) -> bool {
        self.load_error.is_none()
            && self.problem().is_none()
            && (self.dirty() || !self.store.exists())
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Save { overwrite } => match self.store.save(&self.draft, overwrite) {
                Ok(Saved::Written) => {
                    self.saved = self.draft.clone();
                    self.conflict = false;
                    self.message = Some(Ok("saved; a running cat picks it up at once".into()));
                }
                Ok(Saved::Conflict) => self.conflict = true,
                Err(error) => self.message = Some(Err(format!("{error:#}"))),
            },
            Action::Revert => {
                self.load();
                self.message = self
                    .load_error
                    .is_none()
                    .then(|| Ok("reloaded from disk".into()));
            }
            Action::Defaults => {
                self.edit(Settings::default());
                self.message = Some(Ok("defaults shown; Save to keep them".into()));
            }
        }
    }

    fn check_disk(&mut self) {
        if self.disk_checked.elapsed() < CHECK_DISK_EVERY {
            return;
        }
        self.disk_checked = Instant::now();
        if self.store.changed() {
            if self.dirty() {
                self.conflict = true;
            } else {
                self.apply(Action::Revert);
            }
        }
    }

    fn receive(&mut self, context: &egui::Context) {
        while let Ok(reply) = self.preview.replies.try_recv() {
            match reply {
                Reply::Animation(result) => self.animations.answered(context, result),
                Reply::Thumbnail(model, result) => self.general.thumbnail(context, model, result),
            }
        }
        while let Ok(update) = self.remote.updates.try_recv() {
            match update {
                Update::Status(status) => self.status = Some(status),
                Update::Sent(result) => self.message = Some(result),
            }
        }
    }

    fn send(&mut self, line: String) {
        if self.remote.commands.send(line).is_err() {
            self.message = Some(Err("the overlay client has stopped".into()));
        }
    }

    fn keys(&mut self, context: &egui::Context) -> Option<Action> {
        let pressed = |key| context.input_mut(|input| input.consume_key(Modifiers::COMMAND, key));
        for (tab, _, key) in TABS {
            if pressed(key) {
                self.tab = tab;
            }
        }
        if pressed(Key::W) || pressed(Key::Q) {
            context.send_viewport_cmd(ViewportCommand::Close);
        }
        (pressed(Key::S) && self.can_save()).then_some(Action::Save { overwrite: false })
    }

    fn tabs(&mut self, context: &egui::Context) {
        egui::TopBottomPanel::top("tabs").show(context, |ui| {
            ui.horizontal(|ui| {
                for (index, (tab, title, _)) in TABS.into_iter().enumerate() {
                    if ui
                        .selectable_value(&mut self.tab, tab, title)
                        .on_hover_text(format!("Ctrl+{}", index + 1))
                        .clicked()
                    {
                        self.animations.refresh();
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::widgets::global_theme_preference_buttons(ui);
                });
            });
        });
    }

    fn bottom(&mut self, context: &egui::Context, action: &mut Option<Action>) {
        egui::TopBottomPanel::bottom("save").show(context, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                match &self.status {
                    Some(Ok(status)) => {
                        let paused = status.contains("paused=true");
                        ui.label(if paused { "Cat paused" } else { "Cat running" })
                            .on_hover_text(status);
                        if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                            self.send(if paused { "resume" } else { "pause" }.into());
                        }
                    }
                    Some(Err(error)) => {
                        ui.label("Cat not running")
                            .on_hover_text(format!("{error}\nStart it with: catcursor run"));
                    }
                    None => {
                        ui.label("Looking for the cat…");
                    }
                }
                ui.separator();
                match &self.message {
                    Some(Ok(message)) => {
                        ui.label(message);
                    }
                    Some(Err(error)) => {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    None => {}
                }
            });
            if let Some(problem) = self.problem().filter(|_| self.load_error.is_none()) {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(self.can_save(), egui::Button::new("Save"))
                    .on_hover_text("Ctrl+S")
                    .clicked()
                {
                    *action = Some(Action::Save { overwrite: false });
                }
                if ui
                    .add_enabled(self.dirty(), egui::Button::new("Revert"))
                    .clicked()
                {
                    *action = Some(Action::Revert);
                }
                if ui
                    .add_enabled(
                        self.load_error.is_none(),
                        egui::Button::new("Reset to defaults"),
                    )
                    .clicked()
                {
                    *action = Some(Action::Defaults);
                }
                if self.dirty() {
                    ui.colored_label(ui.visuals().warn_fg_color, "Unsaved changes");
                }
                ui.weak(self.store.path.display().to_string());
            });
            ui.add_space(2.0);
        });
    }

    fn banner(&mut self, context: &egui::Context, action: &mut Option<Action>) {
        if self.load_error.is_none() && !self.conflict {
            return;
        }
        egui::TopBottomPanel::top("banner").show(context, |ui| {
            if let Some(error) = &self.load_error {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("The config file cannot be used and is left as it is. Fix it, then reload.\n{error}"),
                );
                if ui.button("Reload").clicked() {
                    *action = Some(Action::Revert);
                }
            } else {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "The config file was changed by something else.",
                );
                ui.horizontal(|ui| {
                    if ui.button("Reload and drop my changes").clicked() {
                        *action = Some(Action::Revert);
                    }
                    let overwrite = egui::Button::new("Overwrite with my settings");
                    if ui.add_enabled(self.problem().is_none(), overwrite).clicked() {
                        *action = Some(Action::Save { overwrite: true });
                    }
                });
            }
        });
    }

    fn content(&mut self, context: &egui::Context) {
        let mut event = None;
        egui::CentralPanel::default().show(context, |ui| {
            if self.load_error.is_some() {
                ui.disable();
            }
            if self.tab == Tab::Animations {
                self.animations
                    .show(ui, &mut self.draft, &self.preview.requests);
                return;
            }
            egui::ScrollArea::both()
                .id_salt(TABS[self.tab as usize].1)
                .auto_shrink(false)
                .show(ui, |ui| match self.tab {
                    Tab::General => self
                        .general
                        .show(ui, &mut self.draft, &self.preview.requests),
                    Tab::Behaviour => self.behaviour(ui),
                    Tab::Events => {
                        event = events::show(ui, &mut self.draft, &mut self.custom, &self.saved)
                    }
                    Tab::Animations => {}
                });
        });
        if events::custom_problem(&self.custom).is_none() {
            self.draft.custom = self.custom.iter().cloned().collect();
        }
        match event {
            Some(events::Action::Test(name)) => self.send(format!("react {name}")),
            Some(events::Action::Preview(state)) => {
                self.animations.select(state);
                self.animations.refresh();
                self.tab = Tab::Animations;
            }
            None => {}
        }
    }

    fn behaviour(&mut self, ui: &mut egui::Ui) {
        let problem = self.draft.validate().err();
        behaviour::show(ui, &mut self.draft, problem.as_deref());
        ui.add_space(6.0);
        ui.heading("Terminal");
        ui.horizontal(|ui| {
            let label = ui.label("Exit codes to ignore");
            if ui
                .text_edit_singleline(&mut self.exit_codes)
                .labelled_by(label.id)
                .changed()
            {
                match parse_codes(&self.exit_codes) {
                    Ok(codes) => {
                        self.draft.terminal.ignore_exit_codes = codes;
                        self.exit_codes_error = None;
                    }
                    Err(error) => self.exit_codes_error = Some(error),
                }
            }
        });
        ui.weak("Commands ending with these are not reported as failed. Separate with commas.");
        if let Some(error) = &self.exit_codes_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }

    fn confirm_close(&mut self, context: &egui::Context, action: &mut Option<Action>) {
        if context.input(|input| input.viewport().close_requested())
            && self.dirty()
            && !self.close_confirmed
        {
            context.send_viewport_cmd(ViewportCommand::CancelClose);
            self.closing = true;
        }
        if !self.closing {
            return;
        }
        egui::Modal::new("close".into()).show(context, |ui| {
            ui.heading("Save your changes?");
            ui.horizontal(|ui| {
                let save = egui::Button::new("Save and close");
                if ui.add_enabled(self.can_save(), save).clicked() {
                    *action = Some(Action::Save { overwrite: false });
                    self.close_confirmed = true;
                    self.closing = false;
                }
                if ui.button("Discard").clicked() {
                    self.close_confirmed = true;
                    context.send_viewport_cmd(ViewportCommand::Close);
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.closing = false;
                }
            });
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive(context);
        self.check_disk();
        let dropped = context.input(|input| {
            input
                .raw
                .dropped_files
                .first()
                .and_then(|file| file.path.clone())
        });
        if let Some(folder) = dropped {
            self.general.dropped(folder);
            self.tab = Tab::General;
        }
        let mut action = self.keys(context);
        self.tabs(context);
        self.banner(context, &mut action);
        self.bottom(context, &mut action);
        self.content(context);
        self.confirm_close(context, &mut action);
        if let Some(action) = action {
            self.apply(action);
            // "Save and close": close only if the save went through.
            if self.close_confirmed {
                if self.dirty() || self.conflict {
                    self.close_confirmed = false;
                } else {
                    context.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        context.request_repaint_after(CHECK_DISK_EVERY);
    }
}
