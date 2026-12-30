//! `catcursor settings`: the window that edits the config file.

use anyhow::Result;

#[cfg(any(target_os = "linux", windows))]
mod animations;
#[cfg(any(target_os = "linux", windows))]
mod app;
#[cfg(any(target_os = "linux", windows))]
mod behaviour;
#[cfg(any(target_os = "linux", windows))]
mod events;
#[cfg(any(target_os = "linux", windows))]
mod general;
#[cfg(any(target_os = "linux", windows))]
mod models;
#[cfg(any(target_os = "linux", windows))]
mod preview;
#[cfg(any(target_os = "linux", windows))]
mod remote;
#[cfg(any(target_os = "linux", windows))]
mod store;

/// Pick one animation, or `none`.
#[cfg(any(target_os = "linux", windows))]
fn state_combo(
    ui: &mut eframe::egui::Ui,
    salt: impl std::hash::Hash,
    value: &mut String,
) -> eframe::egui::Response {
    use catcursor_core::{settings::NONE, State};

    eframe::egui::ComboBox::from_id_salt(salt)
        .width(130.0)
        .selected_text(value.as_str())
        .show_ui(ui, |ui| {
            for name in std::iter::once(NONE).chain(State::ALL.map(State::as_str)) {
                ui.selectable_value(value, name.to_owned(), name);
            }
        })
        .response
}

#[cfg(any(target_os = "linux", windows))]
pub fn run() -> Result<()> {
    use eframe::egui;

    let store = store::Store::new(crate::config::path()?);
    let size = 64;
    let icon = egui::IconData {
        rgba: catcursor_core::render_icon(size)
            .pixels()
            .iter()
            .flat_map(|pixel| {
                let color = pixel.demultiply();
                [color.red(), color.green(), color.blue(), color.alpha()]
            })
            .collect(),
        width: size,
        height: size,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("catcursor settings")
            .with_app_id("catcursor-settings")
            .with_icon(icon)
            .with_inner_size([960.0, 720.0])
            .with_min_inner_size([640.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native(
        "catcursor settings",
        options,
        Box::new(|context| Ok(Box::new(app::App::new(&context.egui_ctx, store)?))),
    )
    .map_err(|error| anyhow::anyhow!("opening the settings window: {error}"))
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn run() -> Result<()> {
    anyhow::bail!("the settings window is only available on Linux and Windows")
}
