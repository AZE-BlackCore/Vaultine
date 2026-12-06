//! 托盘常驻：关闭窗口时隐藏到托盘，托盘菜单负责「显示 / 锁定 / 退出」。
//!
//! 为什么需要这个：密码管理器是长期挂着用的工具，每次用完点关闭就退出、下次再输一遍主密码，
//! 使用者自然会愿意让窗口一直开着——那比退出更不安全。收进托盘既省了重复解锁，
//! 又让「锁定」变成一个随手能做的动作（托盘右键 → 锁定保险库）。

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;

/// 关闭窗口时是隐藏到托盘，还是真的退出。默认隐藏；用户可在「安全设置」里改成直接退出。
static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(true);

pub fn close_to_tray() -> bool {
    CLOSE_TO_TRAY.load(Ordering::Relaxed)
}

pub fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled, Ordering::Relaxed);
}

fn show_main(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

/// 托盘里的「锁定」：先在 Rust 侧把密钥擦掉，再让前端清界面。
///
/// 顺序不能反。前端可能卡住、正忙或已经失效，而密钥停留的时间只该由 Rust 侧决定；
/// 等界面点头再擦，等于把「锁定」的可靠性交给渲染进程。
pub fn lock_from_tray(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut guard) = state.vault.lock() {
            if let Some(vault) = guard.as_mut() {
                vault.lock();
            }
            *guard = None;
        }
    }
    let _ = app.emit("vault-locked", ());
    show_main(app);
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示窗口", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "锁定保险库", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 Vaultine", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &lock, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip("Vaultine · 本地优先密码管理器")
        .menu(&menu)
        // 左键直接唤回窗口，菜单走右键——和 Windows 上多数托盘程序的习惯一致
        .show_menu_on_left_click(false);

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "lock" => lock_from_tray(app),
            // 退出走托盘菜单：窗口的关闭按钮默认只是收起来
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;

    Ok(())
}