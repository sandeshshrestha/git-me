use std::sync::{Arc, Mutex};

use eframe::egui;

pub type Pending = Arc<Mutex<Option<String>>>;

#[cfg(unix)]
fn socket() -> Option<std::path::PathBuf> {
    dirs::runtime_dir()
        .or_else(dirs::cache_dir)
        .map(|dir| dir.join("gitme.sock"))
}

#[cfg(unix)]
pub fn hand_over() -> bool {
    use std::io::Write;
    let Some(mut stream) = socket().and_then(|path| std::os::unix::net::UnixStream::connect(path).ok()) else {
        return false;
    };
    let token = std::env::var("XDG_ACTIVATION_TOKEN")
        .or_else(|_| std::env::var("DESKTOP_STARTUP_ID"))
        .unwrap_or_default();
    stream.write_all(format!("{token}\n").as_bytes()).is_ok()
}

#[cfg(unix)]
pub fn listen(ctx: egui::Context) -> Pending {
    use std::io::{BufRead, BufReader, Read};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    use std::time::Duration;

    let pending = Pending::default();
    let Some(path) = socket() else { return pending };
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        return pending;
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    let slot = pending.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
            let mut line = String::new();
            let _ = BufReader::new(stream.take(512)).read_line(&mut line);
            let token = line.trim().chars().filter(char::is_ascii_graphic).collect();
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(token);
            }
            ctx.request_repaint();
        }
    });
    pending
}

#[cfg(windows)]
pub fn hand_over() -> bool {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, TRUE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };

    unsafe extern "system" fn check(hwnd: HWND, found: LPARAM) -> i32 {
        let mut buf = [0u16; 256];
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if String::from_utf16_lossy(&buf[..len.max(0) as usize]) != "Window Class" {
            return TRUE;
        }
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        let title = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
        if title != "GitMe" && !title.ends_with(" - GitMe") {
            return TRUE;
        }
        unsafe { *(found as *mut HWND) = hwnd };
        0
    }

    let mut found: HWND = std::ptr::null_mut();
    unsafe { EnumWindows(Some(check), &mut found as *mut HWND as LPARAM) };
    if found.is_null() {
        return false;
    }
    unsafe {
        if IsIconic(found) != 0 {
            ShowWindow(found, SW_RESTORE);
        }
        SetForegroundWindow(found);
    }
    true
}

#[cfg(windows)]
pub fn listen(_ctx: egui::Context) -> Pending {
    Pending::default()
}

pub fn bring_forward(ctx: &egui::Context, frame: &eframe::Frame, pending: &Pending) {
    let Some(token) = pending.lock().ok().and_then(|mut slot| slot.take()) else {
        return;
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    #[cfg(target_os = "linux")]
    if !token.is_empty() {
        wayland::activate(frame, &token);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (frame, token);
}

#[cfg(target_os = "linux")]
mod wayland {
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    use wayland_client::backend::{Backend, ObjectId};
    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::protocol::{wl_registry, wl_surface::WlSurface};
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::{self, XdgActivationV1};

    struct State;

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<XdgActivationV1, ()> for State {
        fn event(
            _: &mut Self,
            _: &XdgActivationV1,
            _: xdg_activation_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    pub fn activate(frame: &eframe::Frame, token: &str) {
        let (Ok(display), Ok(window)) = (frame.display_handle(), frame.window_handle()) else {
            return;
        };
        let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(window)) =
            (display.as_raw(), window.as_raw())
        else {
            return;
        };
        // The handles come from the live window eframe owns, so both pointers are valid here.
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let conn = Connection::from_backend(backend);
        let Ok(id) = (unsafe { ObjectId::from_ptr(WlSurface::interface(), window.surface.as_ptr().cast()) }) else {
            return;
        };
        let Ok(surface) = WlSurface::from_id(&conn, id) else {
            return;
        };
        let Ok((globals, queue)) = registry_queue_init::<State>(&conn) else {
            return;
        };
        let Ok(activation) = globals.bind::<XdgActivationV1, _, _>(&queue.handle(), 1..=1, ()) else {
            return;
        };
        activation.activate(token.to_string(), &surface);
        activation.destroy();
        let _ = conn.flush();
    }
}
