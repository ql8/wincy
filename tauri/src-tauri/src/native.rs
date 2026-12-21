use std::ffi::c_void;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    VK_CONTROL, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
    SetForegroundWindow, ShowWindow, SW_RESTORE,
};

pub fn cursor_pos() -> (i32, i32) {
    unsafe {
        let mut point = POINT::default();
        if GetCursorPos(&mut point).is_ok() {
            (point.x, point.y)
        } else {
            (0, 0)
        }
    }
}

pub fn foreground_window() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

pub fn own_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

pub fn pid_of(hwnd: isize) -> u32 {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(HWND(hwnd as *mut c_void), Some(&mut pid));
        pid
    }
}

pub fn is_own_window(hwnd: isize) -> bool {
    hwnd != 0 && pid_of(hwnd) == own_pid()
}

/// 任务栏、托盘溢出区这类窗口不该被当成粘贴目标
pub fn is_shell_window(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let mut buffer = [0u16; 256];
    let length = unsafe { GetClassNameW(HWND(hwnd as *mut c_void), &mut buffer) } as usize;
    if length == 0 {
        return false;
    }
    let class = String::from_utf16_lossy(&buffer[..length]);
    matches!(
        class.as_str(),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "Progman" | "WorkerW"
    )
}

fn key_input(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// 把焦点还给原来的窗口，再模拟一次 Ctrl + V。
/// 后台进程直接 SetForegroundWindow 常被系统拒绝，所以先把输入队列绑过去再抢焦点。
pub fn paste_to(hwnd: isize) {
    unsafe {
        if hwnd != 0 {
            let handle = HWND(hwnd as *mut c_void);
            // SW_RESTORE 会把最大化窗口还原成普通尺寸，只在最小化时恢复。
            if IsIconic(handle).as_bool() {
                let _ = ShowWindow(handle, SW_RESTORE);
            }
            let target_thread = GetWindowThreadProcessId(handle, None);
            let current_thread = GetCurrentThreadId();
            let attached = target_thread != 0
                && target_thread != current_thread
                && AttachThreadInput(current_thread, target_thread, true).as_bool();
            let _ = SetForegroundWindow(handle);
            if attached {
                let _ = AttachThreadInput(current_thread, target_thread, false);
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        let none = KEYBD_EVENT_FLAGS(0);
        let inputs = [
            key_input(VK_CONTROL, none),
            key_input(VK_V, none),
            key_input(VK_V, KEYEVENTF_KEYUP),
            key_input(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}
