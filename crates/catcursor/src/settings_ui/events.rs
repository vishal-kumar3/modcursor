//! The Events tab: which animation each event plays, and custom events.

use super::state_combo;
use catcursor_core::settings::{Reactions, NONE};
use catcursor_core::{Settings, State};
use eframe::egui;

pub struct Event {
    pub key: &'static str,
    label: &'static str,
    get: fn(&mut Reactions) -> &mut String,
    /// The `catcursor react` name that plays whatever this event is mapped to.
    react: Option<&'static str>,
}

macro_rules! event {
    ($key:ident, $label:literal, $react:expr) => {
        Event {
            key: stringify!($key),
            label: $label,
            get: |r| &mut r.$key,
            react: $react,
        }
    };
}

pub const EVENTS: &[Event] = &[
    event!(left_click, "Left click", None),
    event!(right_click, "Right click", None),
    event!(middle_click, "Middle click", None),
    event!(drag, "Drag", None),
    event!(scroll_up, "Scroll up", None),
    event!(scroll_down, "Scroll down", None),
    event!(slow_shake, "Slow shake", Some("purr")),
    event!(fast_shake, "Fast shake", Some("shake")),
    event!(typing, "Typing", Some("typing")),
    event!(volume, "Volume change", Some("volume")),
    event!(
        command_not_found,
        "Command not found",
        Some("command-not-found")
    ),
    event!(command_failed, "Command failed", Some("nonzero-exit")),
];

pub enum Action {
    Test(String),
    Preview(State),
}

/// A name that makes the running overlay, with the `saved` settings, play `animation`.
pub fn react_name(animation: &str, saved: &Settings) -> Option<String> {
    let direct = match animation {
        "paw_left" => "paw-left",
        "paw_right" => "paw-right",
        "paw_both" => "paw-both",
        "stretch" | "sleep" | "wake" | "roll" | "load" | "meow" => animation,
        _ => "",
    };
    if !direct.is_empty() && !saved.custom.contains_key(direct) {
        return Some(direct.into());
    }
    let mut reactions = saved.reactions.clone();
    let mapped = EVENTS
        .iter()
        .filter(|event| event.key != "typing")
        .find(|event| event.react.is_some() && (event.get)(&mut reactions) == animation)
        .and_then(|event| event.react.map(str::to_owned));
    mapped.or_else(|| {
        saved
            .custom
            .iter()
            .find(|(_, mapped)| *mapped == animation)
            .map(|(name, _)| name.clone())
    })
}

/// Why the custom rows cannot be saved as they are.
pub fn custom_problem(rows: &[(String, String)]) -> Option<String> {
    rows.iter().enumerate().find_map(|(index, (name, _))| {
        if name.is_empty() {
            Some("custom: an event needs a name".into())
        } else if name.chars().any(|c| c.is_whitespace() || c.is_control()) {
            Some(format!("custom.{name}: a name cannot contain spaces"))
        } else if name == "typing" {
            Some("custom.typing: 'typing' is taken by the Typing event above".into())
        } else if rows[..index].iter().any(|(other, _)| other == name) {
            Some(format!("custom.{name}: the name is used twice"))
        } else {
            None
        }
    })
}

fn buttons(ui: &mut egui::Ui, animation: &str, react: Option<String>, action: &mut Option<Action>) {
    let react = react.filter(|_| animation != NONE);
    let test = ui
        .add_enabled(react.is_some(), egui::Button::new("Test"))
        .on_hover_text("Send it to the running cat, which uses the saved settings.")
        .on_disabled_hover_text("Nothing can trigger this from outside; use Preview.");
    if let (true, Some(name)) = (test.clicked(), react) {
        *action = Some(Action::Test(name));
    }
    let state = State::from_name(animation);
    if ui
        .add_enabled(state.is_some(), egui::Button::new("Preview"))
        .clicked()
    {
        *action = state.map(Action::Preview);
    }
}

pub fn show(
    ui: &mut egui::Ui,
    settings: &mut Settings,
    custom: &mut Vec<(String, String)>,
    saved: &Settings,
) -> Option<Action> {
    let mut action = None;
    ui.heading("Events");
    ui.weak("The animation each event plays; \"none\" ignores the event.");
    egui::Grid::new("events")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for event in EVENTS {
                let label = ui.label(event.label).on_hover_text(event.key);
                let value = (event.get)(&mut settings.reactions);
                state_combo(ui, event.key, value).labelled_by(label.id);
                ui.horizontal(|ui| {
                    let react = match event.react {
                        Some(name) => Some(name.to_owned()),
                        None => react_name(value, saved),
                    };
                    buttons(ui, value, react, &mut action);
                });
                ui.end_row();
            }
        });
    ui.weak("Command events need the shell hooks: catcursor hooks install");

    ui.add_space(12.0);
    ui.heading("Custom events");
    ui.weak("`catcursor react <name>` plays the animation. A name used above overrides it.");
    let mut removed = None;
    egui::Grid::new("custom")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for (index, (name, animation)) in custom.iter_mut().enumerate() {
                ui.add_sized(
                    [180.0, ui.spacing().interact_size.y],
                    egui::TextEdit::singleline(name)
                        .id_salt(("custom-name", index))
                        .hint_text("name"),
                );
                state_combo(ui, ("custom", index), animation);
                ui.horizontal(|ui| {
                    let saved_name = saved.custom.contains_key(name).then(|| name.clone());
                    buttons(ui, animation, saved_name, &mut action);
                    if ui.button("Remove").clicked() {
                        removed = Some(index);
                    }
                });
                ui.end_row();
            }
        });
    if let Some(index) = removed {
        custom.remove(index);
    }
    if ui.button("Add event").clicked() {
        let name = (1..)
            .map(|n| format!("event-{n}"))
            .find(|name| custom.iter().all(|(other, _)| other != name))
            .unwrap_or_default();
        custom.push((name, State::Meow.as_str().into()));
    }
    if let Some(problem) = custom_problem(custom) {
        ui.colored_label(ui.visuals().error_fg_color, problem);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::{custom_problem, react_name};
    use catcursor_core::Settings;

    #[test]
    fn test_buttons_send_a_name_that_plays_the_animation() {
        let mut saved = Settings::default();
        assert_eq!(react_name("paw_left", &saved).as_deref(), Some("paw-left"));
        assert_eq!(react_name("spin_fall", &saved).as_deref(), Some("shake"));
        assert_eq!(react_name("drag", &saved), None);
        saved.custom.insert("meow".into(), "drag".into());
        assert_eq!(react_name("drag", &saved).as_deref(), Some("meow"));
        assert_eq!(react_name("meow", &saved), None);
    }

    #[test]
    fn unusable_custom_names_are_reported() {
        let row = |name: &str| (name.to_owned(), "meow".to_owned());
        assert_eq!(custom_problem(&[row("a"), row("b")]), None);
        for rows in [
            vec![row("")],
            vec![row("a b")],
            vec![row("typing")],
            vec![row("a"), row("a")],
        ] {
            assert!(custom_problem(&rows).is_some(), "{rows:?}");
        }
    }
}
