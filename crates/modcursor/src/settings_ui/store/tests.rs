use super::{update, Saved, Store};
use crate::config::{parse, TEMPLATE};
use modcursor_core::Settings;

/// Every setting away from its default.
fn everything_changed() -> Settings {
    let text = r#"
model = "fox"
scale = 1.7
sound = false
sound_volume = 0.7
replace_cursor = true
[follow]
gap = 41.0
max_speed = 1401.0
acceleration = 5001.0
nudge = 25.0
[facing]
turn_rate = 13.0
head_tilt = 31.0
body_tilt = 11.0
[movement]
walk_speed = 7.0
run_speed = 186.0
[idle]
sit_after = 1.7
lie_after = 4.1
sleep_after = 6.6
[shrink]
size = 0.8
seconds = 0.5
[click]
lunge = false
reach_seconds = 0.17
hold_seconds = 0.09
return_seconds = 0.3
drag_distance = 25.0
[scroll]
ball = false
turns_per_second = 1.5
max_turns_per_second = 4.1
[shake]
min_step = 7.0
reversals = 4
window_seconds = 1.3
fast_speed = 1501.0
decide_seconds = 0.4
cooldown_seconds = 1.3
[terminal]
ignore_exit_codes = [1, -2]
[reactions]
left_click = "meow"
right_click = "meow"
middle_click = "meow"
drag = "none"
scroll_up = "meow"
scroll_down = "meow"
slow_shake = "meow"
fast_shake = "meow"
typing = "none"
volume = "meow"
command_not_found = "meow"
command_failed = "meow"
[custom]
build-done = "purr_turn"
[durations]
meow = 0.3
[sounds]
meow = "none"
[effects]
sleep = false
"#;
    parse(text).unwrap()
}

#[test]
fn every_setting_survives_a_save() {
    let changed = everything_changed();
    let defaults = toml::Table::try_from(Settings::default()).unwrap();
    let values = toml::Table::try_from(&changed).unwrap();
    for (key, default) in &defaults {
        match default.as_table().filter(|table| !table.is_empty()) {
            Some(table) => {
                for (inner, default) in table {
                    assert_ne!(&values[key][inner], default, "{key}.{inner} is not covered");
                }
            }
            None => assert_ne!(&values[key], default, "{key} is not covered"),
        }
    }
    let written = update(TEMPLATE, &changed).unwrap();
    assert_eq!(parse(&written).unwrap(), changed);
    assert!(written.contains("sound_volume = 0.7 "), "{written}");
}

#[test]
fn comments_and_layout_survive_and_unchanged_lines_stay_as_written() {
    let text = "# mine\nscale = 1.50   # big\nsound=false\n\n[follow]\n# near\ngap = 40\n";
    let mut settings = parse(text).unwrap();
    assert_eq!(update(text, &settings).unwrap(), text);
    settings.scale = 2.0;
    settings.follow.gap = 50.0;
    assert_eq!(
        update(text, &settings).unwrap(),
        "# mine\nscale = 2.0   # big\nsound=false\n\n[follow]\n# near\ngap = 50.0\n"
    );
    let template = update(TEMPLATE, &settings).unwrap();
    for line in TEMPLATE.lines().filter(|line| line.starts_with('#')) {
        assert!(template.contains(line), "{line}");
    }
}

#[test]
fn removed_entries_leave_the_file_and_their_comments_do_not() {
    let text = "[custom]\n# keep me\na = \"meow\"\nb = \"meow\"\n# and me\nc = \"meow\"\n\n[sounds]\nmeow = \"none\"\n";
    let mut settings = parse(text).unwrap();
    settings.custom.remove("a");
    settings.custom.remove("c");
    settings.sounds.clear();
    let written = update(text, &settings).unwrap();
    assert_eq!(parse(&written).unwrap(), settings);
    assert!(
        written.contains("# keep me") && written.contains("# and me"),
        "{written}"
    );
    assert!(!written.contains("a =") && !written.contains("meow = "));
}

#[test]
fn inline_tables_are_edited_in_place() {
    let text = "follow = { gap = 1.0 }\ncustom = { a = \"meow\" }\n";
    let mut settings = parse(text).unwrap();
    settings.follow.nudge = 3.0;
    settings.custom.clear();
    let written = update(text, &settings).unwrap();
    assert_eq!(parse(&written).unwrap(), settings);
}

#[test]
fn an_outside_edit_or_a_broken_file_is_not_overwritten() {
    let directory = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/settings-test-{}", std::process::id()));
    let path = directory.join("config.toml");
    let mut store = Store::new(path.clone());
    let mut settings = store.load().unwrap();
    settings.scale = 2.0;
    assert!(matches!(store.save(&settings, false), Ok(Saved::Written)));

    std::fs::write(&path, "# theirs\nscale = 3.0\n").unwrap();
    assert!(matches!(store.save(&settings, false), Ok(Saved::Conflict)));
    assert!(matches!(store.save(&settings, true), Ok(Saved::Written)));
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, "# theirs\nscale = 2.0\n");

    std::fs::write(&path, "scale = ").unwrap();
    assert!(store.load().is_err());
    assert!(store.save(&settings, true).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "scale = ");
    std::fs::remove_dir_all(directory).unwrap();
}
