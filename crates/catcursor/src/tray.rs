use std::sync::mpsc::Sender;

#[cfg(target_os = "linux")]
pub fn spawn(tx: Sender<String>) {
    use ksni::blocking::TrayMethods;

    std::thread::spawn(move || {
        let tray = sni::CatTray::new(tx);
        // The tray service runs on its own thread once registered.
        if let Err(err) = tray.spawn() {
            eprintln!("catcursor: tray unavailable ({err}); use the CLI");
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub fn spawn(_tx: Sender<String>) {}

#[cfg(target_os = "linux")]
mod sni {
    use catcursor_core::draw::render_icon;
    use ksni::menu::StandardItem;
    use ksni::{Icon, MenuItem, Tray};
    use std::sync::mpsc::Sender;

    pub struct CatTray {
        tx: Sender<String>,
        icon: Icon,
    }

    impl CatTray {
        pub fn new(tx: Sender<String>) -> Self {
            let pixmap = render_icon(64);
            // StatusNotifier wants straight-alpha ARGB.
            let data = pixmap
                .pixels()
                .iter()
                .flat_map(|p| {
                    let c = p.demultiply();
                    [c.alpha(), c.red(), c.green(), c.blue()]
                })
                .collect();
            let icon = Icon {
                width: pixmap.width() as i32,
                height: pixmap.height() as i32,
                data,
            };
            Self { tx, icon }
        }
    }

    fn item(label: &str, command: &'static str) -> MenuItem<CatTray> {
        StandardItem {
            label: label.into(),
            activate: Box::new(move |tray: &mut CatTray| {
                let _ = tray.tx.send(command.into());
            }),
            ..Default::default()
        }
        .into()
    }

    impl Tray for CatTray {
        fn id(&self) -> String {
            "catcursor".into()
        }

        fn title(&self) -> String {
            "Catcursor".into()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            vec![self.icon.clone()]
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                item("Settings…", "settings"),
                item("Pause / resume", "toggle"),
                item("Toggle sound", "sound-toggle"),
                item("Quit", "quit"),
            ]
        }
    }
}
