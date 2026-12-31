//! Regenerate the app icon from the renderer:
//! `cargo run -p modcursor-core --example export_icon -- <out.png>`

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "share/icons/hicolor/256x256/apps/modcursor.png".into());
    if let Some(dir) = std::path::Path::new(&out).parent() {
        std::fs::create_dir_all(dir).expect("create icon directory");
    }
    modcursor_core::render_icon(256)
        .save_png(&out)
        .expect("write icon");
}
