#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod native;
mod store;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use store::{write_item_to_clipboard, HistoryStore, ItemView, Settings};

type Shared = Arc<Mutex<AppState>>;

struct AppState {
    store: HistoryStore,
    settings: Settings,
    last_hash: String,
    target_hwnd: isize,
    popup_visible: bool,
    last_height: f64,
    last_width: f64,
    last_position: Option<(i32, i32)>,
    dragging: bool,
    quitting: bool,
}

const WINDOW_WIDTH: f64 = 520.0;
const MAX_WINDOW_WIDTH: f64 = 1040.0;
const PREVIEW_WIDTH: f64 = 520.0;

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_popup(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_popup(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            list_history,
            paste_item,
            pin_item,
            delete_item,
            clear_history,
            hide_popup_cmd,
            resize_popup,
            popup_ready,
            get_settings,
            set_settings,
            get_image_data_url,
            open_settings_cmd,
            app_version,
            popup_moved,
            drag_state,
            move_popup_by
        ])
        .register_uri_scheme_protocol("wincyimg", |ctx, request| {
            let state = ctx.app_handle().state::<Shared>();
            let id = request
                .uri()
                .path()
                .trim_start_matches('/')
                .split('/')
                .next()
                .unwrap_or_default();
            let path = state
                .lock()
                .ok()
                .and_then(|guard| guard.store.image_path(id));
            let bytes = path.and_then(|path| std::fs::read(path).ok());
            match bytes {
                Some(bytes) => tauri::http::Response::builder()
                    .status(tauri::http::StatusCode::OK)
                    .header(tauri::http::header::CONTENT_TYPE, "image/png")
                    .header(tauri::http::header::CACHE_CONTROL, "no-store")
                    .body(bytes)
                    .unwrap(),
                None => tauri::http::Response::builder()
                    .status(tauri::http::StatusCode::NOT_FOUND)
                    .body(Vec::new())
                    .unwrap(),
            }
        })
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let _ = std::fs::create_dir_all(&data_dir);
            let settings = Settings::load(&data_dir);
            let store = HistoryStore::new(
                data_dir.join("history"),
                settings.max_items,
                settings.max_text_length,
            );

            let state: Shared = Arc::new(Mutex::new(AppState {
                store,
                settings: settings.clone(),
                last_hash: String::new(),
                target_hwnd: 0,
                popup_visible: false,
                last_height: 460.0,
                last_width: WINDOW_WIDTH + PREVIEW_WIDTH,
                last_position: None,
                dragging: false,
                quitting: false,
            }));
            app.manage(state.clone());

            let window = WebviewWindowBuilder::new(
                app.handle(),
                "main",
                WebviewUrl::App("index.html".into()),
            )
            .title("Wincy")
            .inner_size(WINDOW_WIDTH + PREVIEW_WIDTH, 460.0)
            .decorations(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .build()?;

            let handle = app.handle().clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::Focused(false) = event {
                    let dragging = match handle.try_state::<Shared>() {
                        Some(state) => state.lock().map(|guard| guard.dragging).unwrap_or(false),
                        None => false,
                    };
                    if !dragging && std::env::var("WINCY_KEEP_OPEN").is_err() {
                        hide_popup(&handle);
                    }
                }
            });


            apply_hotkey(app.handle(), &settings.hotkey);
            sync_autostart(app.handle(), settings.launch_at_login);
            refresh_tray(app.handle())?;
            start_monitor(app.handle().clone(), state.clone());

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("启动 Wincy 失败");

    app.run(|app, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            let state = app.state::<Shared>();
            if !state.lock().map(|value| value.quitting).unwrap_or(false) {
                api.prevent_exit();
            }
        }
    });
}

fn start_monitor(app: tauri::AppHandle, state: Shared) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(350));
        let Some(payload) = clipboard::read() else {
            continue;
        };
        let mut guard = match state.lock() {
            Ok(guard) => guard,
            Err(_) => continue,
        };
        if guard.last_hash == payload.hash {
            continue;
        }
        guard.last_hash = payload.hash.clone();
        if payload.text.len() > guard.settings.max_text_length {
            continue;
        }
        guard.store.add(payload);
        let visible = guard.popup_visible;
        drop(guard);
        if visible {
            let _ = app.emit("history:changed", ());
        }
    });
}

fn position_window(window: &WebviewWindow) {
    let cursor = native::cursor_pos();
    let (area_x, area_y, area_width, area_height) = match window.current_monitor() {
        Ok(Some(monitor)) => {
            let area = monitor.work_area();
            (
                area.position.x,
                area.position.y,
                area.size.width as i32,
                area.size.height as i32,
            )
        }
        _ => (0, 0, 1920, 1080),
    };
    let size = window.outer_size().unwrap_or_default();
    let width = size.width as i32;
    let height = size.height as i32;
    let clamp = |value: i32, min: i32, max: i32| value.clamp(min, max.max(min));
    let x = clamp(cursor.0 - width / 2, area_x + 8, area_x + area_width - width - 8);
    let y = clamp(cursor.1 + 24, area_y + 8, area_y + area_height - height - 8);
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

/// 尺寸变化时不要把窗口拽回鼠标位置，只在超出工作区时做最小修正
fn keep_on_screen(window: &WebviewWindow) {
    let (area_x, area_y, area_width, area_height) = match window.current_monitor() {
        Ok(Some(monitor)) => {
            let area = monitor.work_area();
            (
                area.position.x,
                area.position.y,
                area.size.width as i32,
                area.size.height as i32,
            )
        }
        _ => return,
    };
    let size = window.outer_size().unwrap_or_default();
    let position = match window.outer_position() {
        Ok(position) => position,
        Err(_) => return,
    };
    let width = size.width as i32;
    let height = size.height as i32;
    let clamp = |value: i32, min: i32, max: i32| value.clamp(min, max.max(min));
    let x = clamp(position.x, area_x + 8, area_x + area_width - width - 8);
    let y = clamp(position.y, area_y + 8, area_y + area_height - height - 8);
    if x != position.x || y != position.y {
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

fn show_popup(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<Shared>() else {
        return;
    };
    let foreground = native::foreground_window();
    {
        let mut guard = match state.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        if guard.popup_visible {
            return;
        }
        if foreground != 0 && !native::is_own_window(foreground) && !native::is_shell_window(foreground) {
            guard.target_hwnd = foreground;
        }
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let (height, width) = state
        .lock()
        .map(|guard| (guard.last_height, guard.last_width))
        .unwrap_or((460.0, WINDOW_WIDTH + PREVIEW_WIDTH));
    let dragged = state.lock().ok().and_then(|guard| guard.last_position);
    let _ = window.set_size(LogicalSize::new(width, height));
    // 用户拖过之后就固定在他放的位置，否则跟随鼠标
    if let Some((x, y)) = dragged {
        let _ = window.set_position(PhysicalPosition::new(x, y));
        keep_on_screen(&window);
    } else {
        position_window(&window);
    }
    let _ = window.show();
    let _ = window.set_focus();
    if let Ok(mut guard) = state.lock() {
        guard.popup_visible = true;
    }
    let _ = app.emit("popup:show", ());
}

fn hide_popup(app: &tauri::AppHandle) {
    let visible = match app.try_state::<Shared>() {
        Some(state) => match state.lock() {
            Ok(mut guard) => {
                let was = guard.popup_visible;
                guard.popup_visible = false;
                was
            }
            Err(_) => false,
        },
        None => false,
    };
    if !visible {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

fn toggle_popup(app: &tauri::AppHandle) {
    let visible = match app.try_state::<Shared>() {
        Some(state) => state.lock().map(|guard| guard.popup_visible).unwrap_or(false),
        None => false,
    };
    if visible {
        hide_popup(app);
    } else {
        show_popup(app);
    }
}

fn apply_hotkey(app: &tauri::AppHandle, hotkey: &str) -> bool {
    let _ = app.global_shortcut().unregister_all();
    let Some(shortcut) = parse_shortcut(hotkey) else {
        return hotkey.is_empty();
    };
    match app.global_shortcut().register(shortcut) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("[wincy] 快捷键注册失败: {error}");
            false
        }
    }
}

fn parse_shortcut(value: &str) -> Option<Shortcut> {
    let mut modifiers = Modifiers::empty();
    let mut code = None;
    for part in value.split('+') {
        match part.trim().to_lowercase().as_str() {
            "control" | "ctrl" => modifiers |= Modifiers::CONTROL,
            "alt" => modifiers |= Modifiers::ALT,
            "shift" => modifiers |= Modifiers::SHIFT,
            "super" | "meta" | "win" => modifiers |= Modifiers::SUPER,
            other => code = code_from(other),
        }
    }
    Some(Shortcut::new(Some(modifiers), code?))
}

fn code_from(value: &str) -> Option<Code> {
    let code = match value.to_uppercase().as_str() {
        "A" => Code::KeyA,
        "B" => Code::KeyB,
        "C" => Code::KeyC,
        "D" => Code::KeyD,
        "E" => Code::KeyE,
        "F" => Code::KeyF,
        "G" => Code::KeyG,
        "H" => Code::KeyH,
        "I" => Code::KeyI,
        "J" => Code::KeyJ,
        "K" => Code::KeyK,
        "L" => Code::KeyL,
        "M" => Code::KeyM,
        "N" => Code::KeyN,
        "O" => Code::KeyO,
        "P" => Code::KeyP,
        "Q" => Code::KeyQ,
        "R" => Code::KeyR,
        "S" => Code::KeyS,
        "T" => Code::KeyT,
        "U" => Code::KeyU,
        "V" => Code::KeyV,
        "W" => Code::KeyW,
        "X" => Code::KeyX,
        "Y" => Code::KeyY,
        "Z" => Code::KeyZ,
        "0" => Code::Digit0,
        "1" => Code::Digit1,
        "2" => Code::Digit2,
        "3" => Code::Digit3,
        "4" => Code::Digit4,
        "5" => Code::Digit5,
        "6" => Code::Digit6,
        "7" => Code::Digit7,
        "8" => Code::Digit8,
        "9" => Code::Digit9,
        "F1" => Code::F1,
        "F2" => Code::F2,
        "F3" => Code::F3,
        "F4" => Code::F4,
        "F5" => Code::F5,
        "F6" => Code::F6,
        "F7" => Code::F7,
        "F8" => Code::F8,
        "F9" => Code::F9,
        "F10" => Code::F10,
        "F11" => Code::F11,
        "F12" => Code::F12,
        "SPACE" => Code::Space,
        "COMMA" => Code::Comma,
        "PERIOD" => Code::Period,
        "SLASH" => Code::Slash,
        "SEMICOLON" => Code::Semicolon,
        "QUOTE" => Code::Quote,
        "BACKQUOTE" => Code::Backquote,
        "MINUS" => Code::Minus,
        "EQUAL" => Code::Equal,
        "BRACKETLEFT" => Code::BracketLeft,
        "BRACKETRIGHT" => Code::BracketRight,
        "BACKSLASH" => Code::Backslash,
        _ => return None,
    };
    Some(code)
}

fn sync_autostart(app: &tauri::AppHandle, enabled: bool) {
    use tauri_plugin_autostart::ManagerExt as _;
    let manager = app.autolaunch();
    let _ = if enabled { manager.enable() } else { manager.disable() };
}

fn refresh_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let label = match app.try_state::<Shared>() {
        Some(state) => match state.lock() {
            Ok(guard) => {
                if guard.settings.launch_at_login {
                    "开机自启动 ✓"
                } else {
                    "开机自启动"
                }
            }
            Err(_) => "开机自启动",
        },
        None => "开机自启动",
    };

    let show = MenuItemBuilder::with_id("show", "显示剪贴板历史").build(app)?;
    let clear = MenuItemBuilder::with_id("clear", "清除历史记录").build(app)?;
    let settings = MenuItemBuilder::with_id("settings", "设置...").build(app)?;
    let launch = MenuItemBuilder::with_id("launch", label).build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "退出 Wincy").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&show)
        .item(&clear)
        .item(&settings)
        .separator()
        .item(&launch)
        .separator()
        .item(&quit)
        .build()?;

    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_menu(Some(menu));
        return Ok(());
    }

    TrayIconBuilder::with_id("main")
        .icon(tauri::include_image!("icons/32x32.png"))
        .tooltip("Wincy 剪贴板历史")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_popup(app),
            "clear" => {
                if let Some(state) = app.try_state::<Shared>() {
                    if let Ok(mut guard) = state.lock() {
                        guard.store.clear(false);
                    }
                }
                let _ = app.emit("history:changed", ());
            }
            "settings" => {
                let _ = open_settings_window(app);
            }
            "launch" => {
                let next = match app.try_state::<Shared>() {
                    Some(state) => match state.lock() {
                        Ok(mut guard) => {
                            guard.settings.launch_at_login = !guard.settings.launch_at_login;
                            if let Ok(dir) = app.path().app_data_dir() {
                                guard.settings.save(&dir);
                            }
                            guard.settings.launch_at_login
                        }
                        Err(_) => false,
                    },
                    None => false,
                };
                sync_autostart(app, next);
                let _ = refresh_tray(app);
                emit_settings(app);
            }
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // 右键要留给上下文菜单，否则菜单和面板会互相打断
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_popup(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn quit_app(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<Shared>() {
        if let Ok(mut guard) = state.lock() {
            guard.quitting = true;
        }
    }
    app.exit(0);
}

fn emit_settings(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<Shared>() {
        if let Ok(guard) = state.lock() {
            let _ = app.emit("settings:changed", guard.settings.clone());
        }
    }
}

fn open_settings_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        "settings",
        WebviewUrl::App("settings.html".into()),
    )
    .title("Wincy 设置")
    .inner_size(460.0, 430.0)
    .resizable(false)
    .build()?;
    Ok(())
}

#[tauri::command]
fn list_history(state: tauri::State<'_, Shared>) -> Vec<ItemView> {
    state.lock().map(|guard| guard.store.views()).unwrap_or_default()
}

#[tauri::command]
fn paste_item(
    app: tauri::AppHandle,
    state: tauri::State<'_, Shared>,
    id: String,
    paste: Option<bool>,
) -> bool {
    let item = match state.lock() {
        Ok(guard) => guard.store.get(&id).cloned(),
        Err(_) => None,
    };
    let Some(item) = item else {
        return false;
    };
    write_item_to_clipboard(&item);
    if let Ok(mut guard) = state.lock() {
        guard.store.touch(&id);
        if let Some(snapshot) = clipboard::read() {
            guard.last_hash = snapshot.hash;
        }
    }
    let (target, automatic) = match state.lock() {
        Ok(guard) => (guard.target_hwnd, guard.settings.paste_automatically),
        Err(_) => (0, false),
    };
    hide_popup(&app);
    if paste.unwrap_or(true) && automatic && target != 0 {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            native::paste_to(target);
        });
    }
    true
}

#[tauri::command]
fn pin_item(state: tauri::State<'_, Shared>, id: String) -> bool {
    state.lock().map(|mut guard| guard.store.toggle_pin(&id)).unwrap_or(false)
}

#[tauri::command]
fn delete_item(state: tauri::State<'_, Shared>, id: String) -> bool {
    state.lock().map(|mut guard| guard.store.remove(&id)).unwrap_or(false)
}

#[tauri::command]
fn clear_history(app: tauri::AppHandle, state: tauri::State<'_, Shared>, all: Option<bool>) -> bool {
    let done = state
        .lock()
        .map(|mut guard| {
            guard.store.clear(all.unwrap_or(false));
            true
        })
        .unwrap_or(false);
    let _ = app.emit("history:changed", ());
    done
}

#[tauri::command]
fn hide_popup_cmd(app: tauri::AppHandle) {
    hide_popup(&app);
}

#[tauri::command]
fn popup_ready() {}

#[tauri::command]
fn move_popup_by(app: tauri::AppHandle, state: tauri::State<'_, Shared>, dx: f64, dy: f64) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    // 网页里的位移是逻辑像素，窗口位置是物理像素，高分屏下要按缩放比换算
    let scale = window.scale_factor().unwrap_or(1.0);
    if let (Ok(position), Ok(mut guard)) = (window.outer_position(), state.lock()) {
        let x = position.x + (dx * scale) as i32;
        let y = position.y + (dy * scale) as i32;
        let _ = window.set_position(PhysicalPosition::new(x, y));
        guard.last_position = Some((x, y));
    }
}

#[tauri::command]
fn drag_state(state: tauri::State<'_, Shared>, active: bool) {
    if let Ok(mut guard) = state.lock() {
        guard.dragging = active;
    }
}

#[tauri::command]
fn popup_moved(app: tauri::AppHandle, state: tauri::State<'_, Shared>) {
    if let Some(window) = app.get_webview_window("main") {
        if let Ok(position) = window.outer_position() {
            if let Ok(mut guard) = state.lock() {
                guard.dragging = false;
                guard.last_position = Some((position.x, position.y));
            }
        }
    }
}

#[tauri::command]
fn resize_popup(
    app: tauri::AppHandle,
    state: tauri::State<'_, Shared>,
    height: f64,
    width: Option<f64>,
) {
    let height = height.clamp(130.0, 640.0);
    let width = width
        .unwrap_or(WINDOW_WIDTH + PREVIEW_WIDTH)
        .clamp(WINDOW_WIDTH, MAX_WINDOW_WIDTH);
    if let Ok(mut guard) = state.lock() {
        guard.last_height = height;
        guard.last_width = width;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_size(LogicalSize::new(width, height));
        keep_on_screen(&window);
    }
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, Shared>) -> Settings {
    state.lock().map(|guard| guard.settings.clone()).unwrap_or_default()
}

#[tauri::command]
fn set_settings(
    app: tauri::AppHandle,
    state: tauri::State<'_, Shared>,
    mut settings: Settings,
) -> Settings {
    let previous_hotkey = state
        .lock()
        .map(|guard| guard.settings.hotkey.clone())
        .unwrap_or_default();
    if !apply_hotkey(&app, &settings.hotkey) && !previous_hotkey.is_empty() {
        settings.hotkey = previous_hotkey;
        apply_hotkey(&app, &settings.hotkey);
    }
    if let Ok(mut guard) = state.lock() {
        guard.store.max_items = settings.max_items;
        guard.settings = settings.clone();
    }
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        settings.save(&dir);
    }
    apply_hotkey(&app, &settings.hotkey);
    sync_autostart(&app, settings.launch_at_login);
    let _ = refresh_tray(&app);
    emit_settings(&app);
    settings
}

#[tauri::command]
fn get_image_data_url(state: tauri::State<'_, Shared>, id: String) -> String {
    let path = match state.lock() {
        Ok(guard) => guard.store.get(&id).map(|item| item.image_path.clone()),
        Err(_) => None,
    };
    let Some(path) = path else {
        return String::new();
    };
    match std::fs::read(&path) {
        Ok(bytes) => format!("data:image/png;base64,{}", BASE64.encode(&bytes)),
        Err(_) => String::new(),
    }
}

#[tauri::command]
fn open_settings_cmd(app: tauri::AppHandle) {
    let _ = open_settings_window(&app);
}

#[tauri::command]
fn app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
