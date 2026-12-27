use std::{cell::RefCell, sync::{Arc, OnceLock}};
use futures::{StreamExt, channel::mpsc};
use gpui::{App, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::{TrayIconBuilder, TrayIcon, TrayIconEvent, Icon, MouseButton, MouseButtonState, menu::{Menu, MenuEvent, MenuItem}};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{ShowWindowAsync, SW_HIDE, SW_SHOW, SW_RESTORE, IsIconic, SetForegroundWindow}};
use crate::{host::DesktopHost, notify::Target};

#[derive(Copy, Clone, PartialEq, Eq)]
pub struct Voice { pub connected: bool, pub muted: bool, pub blocked: bool }
pub enum VoiceAction { Toggle, Disconnect }
impl Voice {
    fn apply(self, mic: &MenuItem, leave: &MenuItem) {
        mic.set_text(if self.muted || self.blocked { "Unmute" } else { "Mute" });
        mic.set_enabled(self.connected && !self.blocked);
        leave.set_enabled(self.connected);
    }
}
enum Action { Voice(VoiceAction), Show, Open(Target), Quit }
static TX: OnceLock<mpsc::UnboundedSender<Action>> = OnceLock::new();
thread_local! {
    static ICON: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
}
pub fn running() -> bool { ICON.with_borrow(|i| i.is_some()) }
pub fn notification(target: Target) {
    if let Some(tx) = TX.get() { let _ = tx.unbounded_send(Action::Open(target)); }
}
fn hwnd(w: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(w).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}
pub fn hide(w: &mut Window) {
    if let Some(h) = hwnd(w) {
        // The borrowed main window owns this HWND.
        if unsafe { ShowWindowAsync(h, SW_HIDE) }.as_bool() { return; }
    }
    w.minimize_window();
}
pub fn activate(cx: &mut App) {
    if let Some(main) = cx.try_global::<Main>() {
        let handle = main.0;
        let _ = handle.update(cx, |_, w, _| {
            if let Some(h) = hwnd(w) {
                // Use only a live window owned by this application.
                unsafe {
                    let _ = ShowWindowAsync(h, if IsIconic(h).as_bool() { SW_RESTORE } else { SW_SHOW });
                    let _ = SetForegroundWindow(h);
                }
            }
            w.activate_window();
        });
    }
}
struct Main(gpui::AnyWindowHandle);
impl gpui::Global for Main {}
pub fn bind<H: DesktopHost>(cx: &mut App, w: &Window, view: gpui::WeakEntity<H>) {
    cx.set_global(Main(w.window_handle()));
    let (tx, mut rx) = mpsc::unbounded();
    if TX.set(tx.clone()).is_err() { return; }
    let observed = view.clone();
    cx.spawn(async move |cx| {
        while let Some(action) = rx.next().await {
            cx.update(|cx| {
                if matches!(action, Action::Quit) { H::quit(cx); return; }
                if let Action::Voice(cmd) = action {
                    if let Some(v) = view.upgrade() { v.update(cx, |a, cx| a.tray_action(cmd, cx)); }
                    return;
                }
                activate(cx);
                if let Action::Open(t) = action && let Some(v) = view.upgrade() {
                    v.update(cx, |a, cx| { a.open_notification(t, cx); cx.notify(); });
                }
            });
        }
    }).detach();
    let menu = Menu::new();
    let open = MenuItem::with_id("phoenix-open", "Open Discord Phoenix", true, None);
    let quit = MenuItem::with_id("phoenix-quit", "Quit", true, None);
    let mic = MenuItem::with_id("phoenix-mic", "Mute", false, None);
    let leave = MenuItem::with_id("phoenix-leave", "Disconnect", false, None);
    let separator = tray_icon::menu::PredefinedMenuItem::separator;
    if menu.append_items(&[&open, &separator(), &mic, &leave, &separator(), &quit]).is_err() { return; }
    if let Some(v) = observed.upgrade() {
        let mut previous = v.read(cx).tray_voice();
        previous.apply(&mic, &leave);
        cx.observe(&v, move |v, cx| {
            let next = v.read(cx).tray_voice();
            if next != previous {
                next.apply(&mic, &leave);
                previous = next;
            }
        }).detach();
    }
    let Ok(img) = image::load_from_memory_with_format(crate::WINDOW_ICON_PNG, image::ImageFormat::Png) else { return };
    let rgba = img.resize_exact(32,32,image::imageops::FilterType::Lanczos3).into_rgba8();
    let Ok(icon) = Icon::from_rgba(rgba.into_raw(),32,32) else { return };
    let tray = TrayIconBuilder::new().with_tooltip("Discord Phoenix").with_icon(icon)
        .with_menu(Box::new(menu)).with_menu_on_left_click(false).build();
    let Ok(tray) = tray else { tracing::warn!("Windows tray unavailable"); return };
    ICON.with_borrow_mut(|i| *i = Some(tray));
    let click = tx.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(event, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) {
            let _ = click.unbounded_send(Action::Show);
        }
    }));
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        match event.id.0.as_str() {
            "phoenix-open" => { let _ = tx.unbounded_send(Action::Show); }
            "phoenix-mic" => { let _ = tx.unbounded_send(Action::Voice(VoiceAction::Toggle)); }
            "phoenix-leave" => { let _ = tx.unbounded_send(Action::Voice(VoiceAction::Disconnect)); }
            "phoenix-quit" => { let _ = tx.unbounded_send(Action::Quit); }
            _ => {}
        }
    })));
    cx.on_app_quit(|_| { ICON.with_borrow_mut(|i| i.take()); async {} }).detach();
}
