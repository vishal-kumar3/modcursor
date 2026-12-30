#[cfg(not(windows))]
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

#[cfg(windows)]
pub use win::{remove, spawn};

#[cfg(not(any(target_os = "linux", windows)))]
pub fn spawn(_tx: Sender<String>) {}

#[cfg(windows)]
mod win {
    use anyhow::{ensure, Context, Result};
    use catcursor_core::draw::render_icon;
    use std::cell::OnceCell;
    use std::sync::atomic::{AtomicPtr, Ordering};
    use std::sync::mpsc::Sender;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
        NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyMenu, DispatchMessageW, GetMessageW, GetSystemMetrics, PostMessageW, RegisterClassW,
        RegisterWindowMessageW, SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, MF_STRING,
        MSG, SM_CXSMICON, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE,
        WINDOW_STYLE, WM_APP, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_NULL, WNDCLASSW,
    };

    const ICON_ID: u32 = 1;
    const CALLBACK: u32 = WM_APP + 1;
    const MENU: [(PCWSTR, &str); 4] = [
        (w!("Settings\u{2026}"), "settings"),
        (w!("Pause / resume"), "toggle"),
        (w!("Toggle sound"), "sound-toggle"),
        (w!("Quit"), "quit"),
    ];

    /// The window that owns the icon, for `remove`.
    static WINDOW: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

    struct State {
        tx: Sender<String>,
        icon: HICON,
        taskbar_created: u32,
    }

    thread_local! {
        static STATE: OnceCell<State> = const { OnceCell::new() };
    }

    pub fn spawn(tx: Sender<String>) {
        let thread = std::thread::Builder::new()
            .name("catcursor-tray".into())
            .spawn(move || {
                if let Err(err) = run(tx) {
                    eprintln!("catcursor: tray unavailable ({err:#}); use the CLI");
                }
            });
        if let Err(err) = thread {
            eprintln!("catcursor: tray unavailable ({err}); use the CLI");
        }
    }

    /// Take the icon away before the process exits, else Explorer keeps a dead one.
    pub fn remove() {
        let window = WINDOW.swap(std::ptr::null_mut(), Ordering::SeqCst);
        if !window.is_null() {
            let data = icon_data(HWND(window));
            // Fails only if Explorer does not have the icon, so there is nothing to remove.
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        }
    }

    fn run(tx: Sender<String>) -> Result<()> {
        unsafe {
            let instance = HINSTANCE::from(GetModuleHandleW(None).context("module handle")?);
            let class = w!("catcursor-tray");
            let registered = RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            });
            ensure!(registered != 0, windows::core::Error::from_thread());
            let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
            let icon = icon().context("creating the icon")?;
            STATE.with(|state| {
                let _ = state.set(State {
                    tx,
                    icon,
                    taskbar_created,
                });
            });
            // Not a message-only window: those miss the TaskbarCreated broadcast.
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Catcursor"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )
            .context("creating the tray window")?;
            WINDOW.store(window.0, Ordering::SeqCst);
            add(window);

            let mut message = MSG::default();
            loop {
                match GetMessageW(&mut message, None, 0, 0).0 {
                    0 => return Ok(()),
                    -1 => return Err(windows::core::Error::from_thread().into()),
                    _ => {
                        DispatchMessageW(&message);
                    }
                }
            }
        }
    }

    fn icon_data(window: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: ICON_ID,
            ..Default::default()
        }
    }

    fn add(window: HWND) {
        STATE.with(|state| {
            let Some(state) = state.get() else { return };
            let mut data = icon_data(window);
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            data.uCallbackMessage = CALLBACK;
            data.hIcon = state.icon;
            for (to, from) in data.szTip.iter_mut().zip("Catcursor".encode_utf16()) {
                *to = from;
            }
            unsafe {
                if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                    eprintln!(
                        "catcursor: tray unavailable (the taskbar refused the icon); use the CLI"
                    );
                    return;
                }
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                if !Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool() {
                    eprintln!("catcursor: the tray menu may not respond (old notification area)");
                }
            }
        });
    }

    fn icon() -> Result<HICON> {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        let pixmap = render_icon(size as u32);
        let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative: rows run top down.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // Icons take straight-alpha BGRA.
        let bgra: Vec<u8> = pixmap
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.blue(), c.green(), c.red(), c.alpha()]
            })
            .collect();
        // One bit per pixel, rows padded to 16 bits; all zero as alpha does the masking.
        let mask_bits = vec![0u8; (width as usize).div_ceil(16) * 2 * height as usize];
        unsafe {
            let mut bits = std::ptr::null_mut();
            let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
            let mask = CreateBitmap(width, height, 1, 1, Some(mask_bits.as_ptr().cast()));
            let icon = CreateIconIndirect(&ICONINFO {
                fIcon: true.into(),
                hbmMask: mask,
                hbmColor: color,
                ..Default::default()
            });
            // The icon holds copies.
            let _ = DeleteObject(color.into());
            let _ = DeleteObject(mask.into());
            Ok(icon?)
        }
    }

    fn send(command: &str) {
        STATE.with(|state| {
            if let Some(state) = state.get() {
                // Fails only while the overlay is shutting down.
                let _ = state.tx.send(command.into());
            }
        });
    }

    fn show_menu(window: HWND, x: i32, y: i32) -> Result<()> {
        unsafe {
            let menu = CreatePopupMenu()?;
            let chosen = (|| -> Result<i32> {
                for (index, (label, _)) in MENU.iter().enumerate() {
                    AppendMenuW(menu, MF_STRING, index + 1, *label)?;
                }
                // Without this the menu does not close when clicking elsewhere.
                let _ = SetForegroundWindow(window);
                let chosen = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                    x,
                    y,
                    None,
                    window,
                    None,
                );
                PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0))?;
                Ok(chosen.0)
            })();
            DestroyMenu(menu)?;
            let chosen = chosen?;
            if let Some((_, command)) = MENU.get((chosen as usize).wrapping_sub(1)) {
                send(command);
            }
            Ok(())
        }
    }

    unsafe extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == CALLBACK {
            // Version 4: the event is in lParam, the screen position in wParam.
            match u32::from(lparam.0 as u16) {
                WM_LBUTTONDBLCLK => send("settings"),
                WM_CONTEXTMENU => {
                    let x = i32::from(wparam.0 as u16 as i16);
                    let y = i32::from((wparam.0 >> 16) as u16 as i16);
                    if let Err(err) = show_menu(window, x, y) {
                        eprintln!("catcursor: tray menu failed: {err:#}");
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        if STATE.with(|state| state.get().is_some_and(|s| s.taskbar_created == message)) {
            add(window);
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
}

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
