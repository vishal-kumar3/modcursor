//! The Behaviour tab: one row per tuning value.

use eframe::egui::{self, Slider, SliderClamping};
use modcursor_core::Settings;
use std::ops::RangeInclusive;

pub enum Kind {
    Float {
        get: fn(&mut Settings) -> &mut f32,
        range: RangeInclusive<f32>,
        suffix: &'static str,
    },
    Flag(fn(&mut Settings) -> &mut bool),
    Count {
        get: fn(&mut Settings) -> &mut u32,
        range: RangeInclusive<u32>,
    },
}

pub struct Field {
    /// Dotted config key, which validation messages start with.
    pub key: &'static str,
    label: &'static str,
    help: &'static str,
    kind: Kind,
}

macro_rules! float {
    ($($part:ident).+, $label:literal, $range:expr, $suffix:literal, $help:literal) => {
        Field {
            key: stringify!($($part).+),
            label: $label,
            help: $help,
            kind: Kind::Float {
                get: |s| &mut s.$($part).+,
                range: $range,
                suffix: $suffix,
            },
        }
    };
}

macro_rules! flag {
    ($($part:ident).+, $label:literal, $help:literal) => {
        Field {
            key: stringify!($($part).+),
            label: $label,
            help: $help,
            kind: Kind::Flag(|s| &mut s.$($part).+),
        }
    };
}

pub struct Section {
    pub title: &'static str,
    pub note: &'static str,
    pub fields: &'static [Field],
}

pub const SECTIONS: &[Section] = &[
    Section {
        title: "Following",
        note: "How a 3D model keeps the pointer company. 3D only.",
        fields: &[
            float!(
                follow.gap,
                "Gap",
                0.0..=200.0,
                " px",
                "Space between the pointer and the resting pet."
            ),
            float!(
                follow.max_speed,
                "Top speed",
                100.0..=5000.0,
                " px/s",
                "How fast it can chase."
            ),
            float!(
                follow.acceleration,
                "Acceleration",
                500.0..=20000.0,
                " px/s²",
                "How quickly it gets up to speed."
            ),
            float!(
                follow.nudge,
                "Ignore moves under",
                0.0..=100.0,
                " px",
                "Smaller pointer moves only turn its head."
            ),
        ],
    },
    Section {
        title: "Facing",
        note: "How a 3D model looks at the pointer. 3D only.",
        fields: &[
            float!(
                facing.turn_rate,
                "Turn rate",
                1.0..=40.0,
                "",
                "Higher turns faster."
            ),
            float!(
                facing.head_tilt,
                "Head tilt",
                0.0..=60.0,
                "°",
                "With the pointer straight above or below."
            ),
            float!(
                facing.body_tilt,
                "Body tilt",
                0.0..=45.0,
                "°",
                "With the pointer straight above or below."
            ),
        ],
    },
    Section {
        title: "Movement",
        note: "When it walks and runs.",
        fields: &[
            float!(
                movement.walk_speed,
                "Walk above",
                1.0..=100.0,
                " px/s",
                "Faster than this walks."
            ),
            float!(
                movement.run_speed,
                "Run above",
                20.0..=1000.0,
                " px/s",
                "Faster than this runs."
            ),
        ],
    },
    Section {
        title: "Resting",
        note: "Seconds without movement. Each must be longer than the one before.",
        fields: &[
            float!(idle.sit_after, "Sit after", 0.2..=60.0, " s", "Sits down."),
            float!(
                idle.lie_after,
                "Lie down after",
                0.5..=300.0,
                " s",
                "Lies down."
            ),
            float!(
                idle.sleep_after,
                "Sleep after",
                1.0..=600.0,
                " s",
                "Falls asleep."
            ),
        ],
    },
    Section {
        title: "Shrinking",
        note: "A 3D model gets smaller while resting. 3D only.",
        fields: &[
            float!(
                shrink.size,
                "Resting size",
                0.2..=1.0,
                "×",
                "1 never shrinks."
            ),
            float!(
                shrink.seconds,
                "Shrink time",
                0.05..=3.0,
                " s",
                "How long shrinking takes."
            ),
        ],
    },
    Section {
        title: "Clicking and dragging",
        note: "The lunge settings are 3D only.",
        fields: &[
            flag!(
                click.lunge,
                "Lunge at clicks",
                "Dash to the point of a left click."
            ),
            float!(
                click.reach_seconds,
                "Reach time",
                0.02..=1.0,
                " s",
                "Time to get to the point."
            ),
            float!(
                click.hold_seconds,
                "Hold time",
                0.0..=1.0,
                " s",
                "Time spent on the point."
            ),
            float!(
                click.return_seconds,
                "Return time",
                0.02..=1.0,
                " s",
                "Time to get back."
            ),
            float!(
                click.drag_distance,
                "Drag after",
                1.0..=200.0,
                " px",
                "Moving this far with the button held is a drag."
            ),
        ],
    },
    Section {
        title: "Scrolling",
        note: "A 3D model rolls into a ball. 3D only.",
        fields: &[
            flag!(
                scroll.ball,
                "Roll into a ball",
                "Off just plays the scroll animation."
            ),
            float!(
                scroll.turns_per_second,
                "Turn speed",
                0.2..=10.0,
                " turns/s",
                "For one notch of the wheel."
            ),
            float!(
                scroll.max_turns_per_second,
                "Fastest turn speed",
                0.2..=20.0,
                " turns/s",
                "When notches come quickly; at least the turn speed."
            ),
        ],
    },
    Section {
        title: "Shaking",
        note: "What counts as shaking the pointer.",
        fields: &[
            float!(
                shake.min_step,
                "Ignore steps under",
                0.0..=50.0,
                " px",
                "Movement between two samples."
            ),
            Field {
                key: "shake.reversals",
                label: "Direction changes",
                help: "How many make a shake.",
                kind: Kind::Count {
                    get: |s| &mut s.shake.reversals,
                    range: 2..=12,
                },
            },
            float!(
                shake.window_seconds,
                "Within",
                0.2..=5.0,
                " s",
                "Time the changes must happen in."
            ),
            float!(
                shake.fast_speed,
                "Fast from",
                200.0..=6000.0,
                " px/s",
                "Average speed from which a shake is fast."
            ),
            float!(
                shake.decide_seconds,
                "Decide after",
                0.0..=2.0,
                " s",
                "A slow shake waits this long in case it turns fast."
            ),
            float!(
                shake.cooldown_seconds,
                "Cooldown",
                0.0..=10.0,
                " s",
                "Pause between shakes."
            ),
        ],
    },
];

/// `problem` is the current validation message, shown under the value it names.
pub fn show(ui: &mut egui::Ui, settings: &mut Settings, problem: Option<&str>) {
    let mut defaults = Settings::default();
    for section in SECTIONS {
        ui.add_space(6.0);
        ui.heading(section.title);
        ui.weak(section.note);
        egui::Grid::new(section.title)
            .num_columns(3)
            .striped(true)
            .min_col_width(130.0)
            .show(ui, |ui| {
                for field in section.fields {
                    row(ui, field, settings, &mut defaults);
                }
            });
        // Some messages name the group (`idle needs …`) rather than one value.
        let group = section.fields[0].key.split('.').next().unwrap_or_default();
        if let Some(problem) = problem.filter(|problem| {
            section
                .fields
                .iter()
                .any(|field| problem.starts_with(field.key))
                || problem.starts_with(&format!("{group} "))
        }) {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
    }
}

fn row(ui: &mut egui::Ui, field: &Field, settings: &mut Settings, defaults: &mut Settings) {
    let label = ui.label(field.label).on_hover_text(field.key);
    let changed = match &field.kind {
        Kind::Float { get, range, suffix } => {
            let value = get(settings);
            let slider = Slider::new(value, range.clone())
                .clamping(SliderClamping::Edits)
                .logarithmic(*range.start() > 0.0 && range.end() / range.start() >= 40.0)
                .max_decimals(2)
                .suffix(*suffix);
            ui.add(slider).labelled_by(label.id);
            *value != *get(defaults)
        }
        Kind::Flag(get) => {
            let value = get(settings);
            ui.checkbox(value, "").labelled_by(label.id);
            *value != *get(defaults)
        }
        Kind::Count { get, range } => {
            let value = get(settings);
            let slider = Slider::new(value, range.clone()).clamping(SliderClamping::Edits);
            ui.add(slider).labelled_by(label.id);
            *value != *get(defaults)
        }
    };
    ui.horizontal(|ui| {
        if ui
            .add_enabled(changed, egui::Button::new("Default").small())
            .clicked()
        {
            match &field.kind {
                Kind::Float { get, .. } => *get(settings) = *get(defaults),
                Kind::Flag(get) => *get(settings) = *get(defaults),
                Kind::Count { get, .. } => *get(settings) = *get(defaults),
            }
        }
        ui.weak(field.help);
    });
    ui.end_row();
}

#[cfg(test)]
mod tests {
    use super::SECTIONS;
    use crate::settings_ui::events::EVENTS;
    use modcursor_core::Settings;

    #[test]
    fn no_setting_is_missing_from_the_window() {
        // Edited by the other tabs, and the exit codes below the sections.
        let elsewhere = [
            "model",
            "scale",
            "sound",
            "sound_volume",
            "replace_cursor",
            "effects",
            "custom",
            "durations",
            "sounds",
            "terminal.ignore_exit_codes",
        ];
        let mut known: Vec<String> = elsewhere.map(str::to_owned).to_vec();
        known.extend(SECTIONS.iter().flat_map(|s| s.fields).map(|f| f.key.into()));
        known.extend(
            EVENTS
                .iter()
                .map(|event| format!("reactions.{}", event.key)),
        );
        let table = toml::Table::try_from(Settings::default()).unwrap();
        for (key, value) in &table {
            match value.as_table().filter(|table| !table.is_empty()) {
                Some(table) => {
                    for inner in table.keys() {
                        let key = format!("{key}.{inner}");
                        assert!(known.contains(&key), "{key} has no control");
                    }
                }
                None => assert!(known.contains(key), "{key} has no control"),
            }
        }
    }
}
