use gpui::Window;
#[cfg(target_os = "windows")]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub const PRIMARY_MODIFIER_LABEL: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

pub const UI_FONT_FAMILY: &str = if cfg!(target_os = "macos") {
    ".SystemUIFont"
} else if cfg!(target_os = "windows") {
    "Segoe UI"
} else {
    "sans-serif"
};

pub const USES_MACOS_TRAFFIC_LIGHTS: bool = cfg!(target_os = "macos");
pub const MACOS_TRAFFIC_LIGHT_PADDING_PX: f32 = 76.0;

#[cfg(target_os = "windows")]
#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[cfg(target_os = "windows")]
unsafe extern "system" {
    fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
    fn IsZoomed(hwnd: isize) -> i32;
    fn ReleaseCapture() -> i32;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetCursorPos(lp_point: *mut Point) -> i32;
}

#[cfg(target_os = "windows")]
const SW_RESTORE: i32 = 9;
#[cfg(target_os = "windows")]
const SW_MAXIMIZE: i32 = 3;
#[cfg(target_os = "windows")]
const SW_MINIMIZE: i32 = 6;
#[cfg(target_os = "windows")]
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
#[cfg(target_os = "windows")]
const HTCAPTION: usize = 2;

#[cfg(target_os = "windows")]
pub fn get_window_hwnd(window: &Window) -> Option<isize> {
    if let Ok(handle) = HasWindowHandle::window_handle(window)
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        return Some(win32.hwnd.get());
    }
    None
}

pub fn is_window_maximized(window: &Window) -> bool {
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = get_window_hwnd(window) {
        return unsafe { IsZoomed(hwnd) != 0 };
    }
    window.is_maximized()
}

pub fn toggle_maximize(window: &Window) {
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = get_window_hwnd(window) {
        unsafe {
            let is_zoomed = IsZoomed(hwnd) != 0;
            if is_zoomed {
                ShowWindowAsync(hwnd, SW_RESTORE);
            } else {
                ShowWindowAsync(hwnd, SW_MAXIMIZE);
            }
        }
        return;
    }
    window.zoom_window();
}

pub fn minimize_window(window: &Window) {
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = get_window_hwnd(window) {
        unsafe {
            ShowWindowAsync(hwnd, SW_MINIMIZE);
        }
        return;
    }
    window.minimize_window();
}

pub fn start_window_drag(window: &Window) {
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = get_window_hwnd(window) {
        unsafe {
            let mut pt = Point { x: 0, y: 0 };
            let _ = GetCursorPos(&mut pt);
            let lparam = ((pt.y & 0xFFFF) << 16) | (pt.x & 0xFFFF);
            let _ = ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, lparam as isize);
        }
        return;
    }
    window.start_window_move();
}

/// 校验外部 URL 协议安全性（仅允许 http / https / mailto，且禁止空白与控制字符）
pub fn is_safe_external_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

/// 使用系统默认浏览器非阻塞打开安全 URL
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !is_safe_external_url(trimmed) {
        return Err(format!("Unsupported or unsafe URL scheme: {}", url));
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to launch browser: {}", e))
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to launch browser: {}", e))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to launch browser: {}", e))
    }
}

#[cfg(test)]
mod tests {
    use super::is_safe_external_url;

    #[test]
    fn test_external_url_validation() {
        assert!(is_safe_external_url("https://zed.dev/docs"));
        assert!(is_safe_external_url("http://localhost:3000/test?a=1&b=2"));
        assert!(is_safe_external_url("mailto:dev@example.com"));
        assert!(!is_safe_external_url(""));
        assert!(!is_safe_external_url(
            "file:///C:/Windows/System32/calc.exe"
        ));
        assert!(!is_safe_external_url("javascript:alert(1)"));
        assert!(!is_safe_external_url("https://example.com/a b"));
    }
}
