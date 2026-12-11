//! Minimal isolated OS FFI layer. Every `unsafe` block must sit in the narrowest
//! possible scope and carry an explicit `// SAFETY:` invariant comment.

pub(crate) mod hotkey_hook;
pub mod native_drag;

use clipboardx_model::{ForegroundWindowToken, PlatformError};

#[derive(Debug, Clone)]
pub struct ActiveWindowInfo {
    pub app_name: Option<String>,
    pub app_id: Option<String>,
}

/// Checks if the OS clipboard currently holds a confidential/password-manager marker.
pub fn has_confidential_clipboard_marker() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::has_confidential_marker()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Queries metadata about the currently focused foreground application.
pub fn query_active_window_info() -> ActiveWindowInfo {
    #[cfg(target_os = "windows")]
    {
        windows_impl::active_window_info()
    }
    #[cfg(not(target_os = "windows"))]
    {
        ActiveWindowInfo {
            app_name: None,
            app_id: None,
        }
    }
}

/// Captures an opaque token representing the currently focused OS window.
pub fn capture_foreground_window() -> Option<ForegroundWindowToken> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::capture_foreground_hwnd()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Restores input focus to a previously captured OS window token.
pub fn restore_foreground_window(token: ForegroundWindowToken) -> Result<(), PlatformError> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::restore_foreground_hwnd(token)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = token;
        Ok(())
    }
}

/// Polls whether the modifier keys specified in `hotkey_spec` are physically held down.
pub fn is_hotkey_modifier_held(hotkey_spec: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::is_modifier_held(hotkey_spec)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hotkey_spec;
        false
    }
}

/// Returns `true` if any physical modifier key (`Alt`, `Shift`, `Ctrl`, or `Win`) is currently
/// pressed down, allowing `simulate_paste` to wait briefly so synthetic `Ctrl+V` never collides
/// with held shortcut modifiers.
pub fn are_any_modifiers_held() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::are_any_modifiers_held()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Detects whether the current desktop session is a restricted Wayland compositor.
pub fn is_restricted_wayland() -> bool {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE")
                .map(|s| s.eq_ignore_ascii_case("wayland"))
                .unwrap_or(false)
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        false
    }
}

/// Eight-directional resize handle edge for borderless floating windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowResizeEdge {
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    TopLeft,
}

/// Initiates an OS-native borderless window drag on the currently active window.
pub fn begin_native_window_drag() {
    #[cfg(target_os = "windows")]
    {
        windows_impl::begin_window_drag();
    }
}

/// Initiates an OS-native borderless window resize from the specified edge/corner.
pub fn begin_native_window_resize(edge: WindowResizeEdge) {
    #[cfg(target_os = "windows")]
    {
        windows_impl::begin_window_resize(edge);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = edge;
    }
}

/// Records the active native window handle belonging to the current process for edge docking.
pub fn remember_own_window_hwnd() {
    #[cfg(target_os = "windows")]
    {
        windows_impl::remember_own_window_hwnd();
    }
}

/// Returns `true` when the currently focused OS foreground window belongs to this process.
pub fn is_own_process_foreground() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::is_own_process_foreground()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Returns `Some(true/false)` indicating whether the OS cursor currently lies inside our
/// floating window bounds (works reliably even when the window is unfocused), or `None`
/// when OS cursor queries are restricted (e.g. UIPI) or on platforms using toolkit hover events.
pub fn is_cursor_over_own_window() -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::is_cursor_over_own_window()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Updates the always-on-top z-order of the floating window without stealing focus.
pub fn set_own_window_topmost(topmost: bool) {
    #[cfg(target_os = "windows")]
    {
        windows_impl::set_own_window_topmost(topmost);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = topmost;
    }
}

/// Raises the main floating window to the visual front of the desktop (even when Windows
/// ForegroundLock / UIPI prevents an unelevated process from stealing keyboard focus from an
/// elevated terminal/IDE) and requests foreground activation.
pub fn bring_own_window_to_front(keep_topmost: bool) {
    #[cfg(target_os = "windows")]
    {
        windows_impl::bring_own_window_to_front(keep_topmost);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = keep_topmost;
    }
}

/// Clears the cached transient tray popup HWND when the tray menu closes.
pub fn reset_transient_popup_hwnd() {
    #[cfg(target_os = "windows")]
    {
        windows_impl::reset_transient_popup_hwnd();
    }
}

/// Clips the main window's hit area (and drawing) to its visible rounded body, so the
/// transparent shadow margin around a small surface like the mini-capsule no longer swallows
/// clicks meant for other apps. `WM_NCHITTEST`'s `HTTRANSPARENT` only passes clicks to windows
/// of the same thread, so a window region is the only thing other processes respect.
/// The region drops itself as soon as the window is resized, so an expanding panel is never
/// clipped; call again after each capsule placement.
pub fn clip_own_window_to_visual(enabled: bool) {
    #[cfg(target_os = "windows")]
    {
        windows_impl::clip_own_window_to_visual(enabled);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
    }
}

/// Disables OS DWM non-client shadow/rounding and installs `WM_NCHITTEST` pass-through
/// for the transparent outer shadow margin (`phys_shadow_margin`) and corner exterior
/// (`phys_corner_radius`), enabling arbitrary anti-aliased custom-rounded shadows.
pub fn configure_custom_shadow_window(phys_shadow_margin: i32, phys_corner_radius: i32) {
    #[cfg(target_os = "windows")]
    {
        windows_impl::configure_custom_shadow_window(phys_shadow_margin, phys_corner_radius);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (phys_shadow_margin, phys_corner_radius);
    }
}

/// Disables OS DWM shadow/rounding on the currently active transient popup window (such as the
/// custom-rendered tray context menu) without touching the main panel's cached HWND, and positions
/// it cleanly beside the physical anchor `(phys_anchor_x, phys_anchor_y)` inside the monitor work area.
pub fn configure_transient_popup_window(
    phys_anchor_x: i32,
    phys_anchor_y: i32,
    phys_visual_w: i32,
    phys_visual_h: i32,
    phys_shadow_margin: i32,
) {
    #[cfg(target_os = "windows")]
    {
        windows_impl::configure_transient_popup_window(
            phys_anchor_x,
            phys_anchor_y,
            phys_visual_w,
            phys_visual_h,
            phys_shadow_margin,
        );
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (
            phys_anchor_x,
            phys_anchor_y,
            phys_visual_w,
            phys_visual_h,
            phys_shadow_margin,
        );
    }
}

/// Returns the panel's physical visual size `(w, h)` once after the user finishes dragging a
/// resize edge, or `None` when no user resize finished since the last call.
pub fn take_user_resized_visual_size() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::take_user_resized_visual_size()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Returns the current physical screen visual rect `(left, top, right, bottom)` of the main
/// floating window (excluding the transparent outer shadow margin).
pub fn own_window_visual_rect() -> Option<(i32, i32, i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::own_window_visual_rect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Returns the current OS cursor vertical coordinate in physical screen pixels.
pub fn cursor_screen_y() -> Option<i32> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::cursor_screen_y()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Returns the current OS cursor `(x, y)` coordinates in physical screen pixels.
pub fn cursor_screen_pos() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::cursor_screen_pos()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Returns the text caret rectangle `(left, top, right, bottom)` of the foreground app in
/// physical screen pixels, when that app exposes a Win32 caret. Many browser and Electron
/// editors draw their own caret and report nothing; callers fall back to the mouse position.
pub fn foreground_caret_screen_rect() -> Option<(i32, i32, i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::foreground_caret_screen_rect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Returns the work area `(left, top, right, bottom)` in physical pixels of the monitor
/// nearest to the physical screen point `(x, y)`.
pub fn monitor_work_area_at(x: i32, y: i32) -> Option<(i32, i32, i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::monitor_work_area_at(x, y)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (x, y);
        None
    }
}

/// Returns whether the primary (left) physical mouse button is currently held down.
pub fn is_left_mouse_button_down() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::is_left_mouse_button_down()
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// Returns whether any physical mouse button (left, right, or middle) is currently held down,
/// used to detect deliberate clicks outside an unfocused floating panel.
pub fn is_any_mouse_button_down() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::is_any_mouse_button_down()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Moves the floating window's visual top-left corner directly to `(phys_visual_x, phys_visual_y)`
/// without altering size, z-order, or focus (`SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE`),
/// enabling 1:1 zero-latency blind dragging from any surface or item row.
pub fn move_own_window_visual_to(phys_visual_x: i32, phys_visual_y: i32) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::move_own_window_visual_to(phys_visual_x, phys_visual_y)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (phys_visual_x, phys_visual_y);
        false
    }
}

/// Inspects the mini-capsule bounds after dragging: when `snap_threshold_phys > 0` and the
/// capsule lies within `snap_threshold_phys` of a monitor work-area edge, magnetically snaps it
/// to that edge; otherwise leaves it freely floating in place.
/// Returns `(settled_vis_x, settled_vis_y, docked_right_opt)` where `docked_right_opt` is
/// `Some(true)` when docked right, `Some(false)` when docked left, or `None` when floating freely.
pub fn snap_capsule_after_drag(
    phys_margin: i32,
    snap_threshold_phys: i32,
) -> Option<(i32, i32, Option<bool>)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::snap_capsule_after_drag(phys_margin, snap_threshold_phys)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (phys_margin, snap_threshold_phys);
        None
    }
}

/// Returns the monitor work area `(left, top, right, bottom)` in physical screen pixels for the
/// monitor currently hosting the main floating window.
pub fn own_window_monitor_work_area() -> Option<(i32, i32, i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::own_window_monitor_work_area()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Atomically applies exact physical visual bounds `(phys_vis_x, phys_vis_y, phys_vis_w, phys_vis_h)`
/// to the main floating window (accounting for outer transparent shadow margins and non-client delta)
/// without stealing focus.
pub fn apply_own_window_visual_bounds(
    phys_vis_x: i32,
    phys_vis_y: i32,
    phys_vis_w: i32,
    phys_vis_h: i32,
    topmost: Option<bool>,
) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::apply_own_window_visual_bounds(
            phys_vis_x, phys_vis_y, phys_vis_w, phys_vis_h, topmost,
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (phys_vis_x, phys_vis_y, phys_vis_w, phys_vis_h, topmost);
        false
    }
}

/// Geometry parameters for positioning and hit-testing the non-activating hover preview popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoverPopupPlacement {
    pub phys_canvas_w: i32,
    pub phys_canvas_h: i32,
    pub phys_card_w: i32,
    pub phys_card_h: i32,
    pub phys_card_radius: i32,
    pub phys_shadow_margin: i32,
    pub phys_row_center_y: i32,
    pub gap_phys: i32,
}

/// Configures and positions the non-activating interactive hover preview popup window
/// beside the main floating panel (`gap_phys = 8px` logical scaled, vertically centered on
/// `phys_row_center_y`). Keeps the popup window at a constant `(phys_canvas_w, phys_canvas_h)`
/// size so switching between content types never triggers DXGI `ResizeBuffers` or layout drift,
/// while aligning the inner card flush to `main_l - gap` (left) or `main_r + gap` (right) and
/// passing through mouse hit-tests outside the active rounded card rectangle.
/// Returns `true` if placed on the left, `false` if flipped right.
pub fn position_hover_preview_popup(placement: HoverPopupPlacement) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::position_hover_preview_popup(placement)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = placement;
        true
    }
}

/// Returns `Some(true/false)` indicating whether the OS cursor currently lies inside the
/// visible interactive card region of the hover preview popup window, or `None` when OS cursor
/// queries are unavailable so callers fall back cleanly to toolkit hover state.
pub fn is_cursor_over_hover_preview() -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::is_cursor_over_hover_preview()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Returns the local timezone offset relative to UTC in seconds (e.g. `+28800` for `UTC+08:00`).
pub fn local_utc_offset_seconds() -> i32 {
    #[cfg(target_os = "windows")]
    {
        windows_impl::local_utc_offset_seconds()
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_local_utc_offset_seconds()
    }
}

#[cfg(not(target_os = "windows"))]
fn unix_local_utc_offset_seconds() -> i32 {
    use std::sync::OnceLock;
    static OFFSET_SECS: OnceLock<i32> = OnceLock::new();
    *OFFSET_SECS.get_or_init(|| {
        let Ok(out) = std::process::Command::new("date").arg("+%z").output() else {
            return 0;
        };
        let raw = String::from_utf8_lossy(&out.stdout);
        let trimmed = raw.trim();
        if trimmed.len() < 5 {
            return 0;
        }
        let sign = match trimmed.as_bytes()[0] {
            b'-' => -1,
            b'+' => 1,
            _ => return 0,
        };
        let hours = trimmed[1..3].parse::<i32>().unwrap_or(0);
        let mins = trimmed[3..5].parse::<i32>().unwrap_or(0);
        sign * (hours * 3600 + mins * 60)
    })
}

/// Hides the cached hover preview popup window immediately (`SW_HIDE`) without destroying
/// its OS window or GPU swapchain so subsequent hovers display with sub-millisecond latency.
pub fn hide_hover_preview_popup() {
    #[cfg(target_os = "windows")]
    {
        windows_impl::hide_hover_preview_popup();
    }
}

/// Clears the cached hover preview popup HWND when the preview window is destroyed.
pub fn reset_hover_preview_popup_hwnd() {
    #[cfg(target_os = "windows")]
    {
        windows_impl::reset_hover_preview_popup_hwnd();
    }
}

/// Returns the current physical screen origin `(x, y)` of the floating window's *visual*
/// top-left corner (excluding the outer transparent shadow margin).
pub fn own_window_visual_origin() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::own_window_visual_origin()
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Predicts the settled visual top-left origin `(x, y)` that `resize_own_window_clamped` will
/// choose without mutating the native HWND, allowing shell animations to lock the exact anchor
/// edge (`left` vs `right`) before resizing and eliminate 1-frame horizontal jump flashes.
pub fn predict_clamped_visual_origin(
    phys_visual_width: i32,
    phys_visual_height: i32,
    preferred_visual_origin: Option<(i32, i32)>,
    phys_edge_margin: i32,
) -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::predict_clamped_visual_origin(
            phys_visual_width,
            phys_visual_height,
            preferred_visual_origin,
            phys_edge_margin,
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (
            phys_visual_width,
            phys_visual_height,
            preferred_visual_origin,
            phys_edge_margin,
        );
        None
    }
}

/// Atomically resizes the floating window to `(phys_visual_width, phys_visual_height)` while
/// keeping the visual rectangle inside the current monitor's work area (`phys_edge_margin`).
/// Prefers `preferred_visual_origin` (or the current visual top-left corner when `None`) and
/// pulls left/up only as needed to prevent edge clipping. Returns the settled visual origin.
pub fn resize_own_window_clamped(
    phys_visual_width: i32,
    phys_visual_height: i32,
    preferred_visual_origin: Option<(i32, i32)>,
    phys_edge_margin: i32,
) -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::resize_own_window_clamped(
            phys_visual_width,
            phys_visual_height,
            preferred_visual_origin,
            phys_edge_margin,
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (
            phys_visual_width,
            phys_visual_height,
            preferred_visual_origin,
            phys_edge_margin,
        );
        None
    }
}

/// Lists deduplicated display/executable names of currently running desktop applications
/// with visible top-level windows, suitable for picking blacklist targets.
pub fn list_running_desktop_apps() -> Vec<String> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::list_running_desktop_apps()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

/// Checks whether Accessibility permission is granted for synthetic input injection.
pub fn is_accessibility_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos_impl::is_accessibility_trusted()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Hints the OS to trim idle working-set pages while the app rests in capsule or tray standby.
pub fn trim_process_working_set() {
    #[cfg(target_os = "windows")]
    {
        windows_impl::trim_process_working_set();
    }
}

/// RAII OS-level single-instance mutex guard released automatically when the process exits.
pub struct SingleInstanceGuard {
    #[cfg(target_os = "windows")]
    raw_handle: isize,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        windows_impl::close_mutex_handle(self.raw_handle);
    }
}

/// Attempts to claim the per-user ClipboardX single-instance lock.
/// Returns `None` if another ClipboardX process is already running in this user session.
pub fn try_acquire_single_instance() -> Option<SingleInstanceGuard> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::try_acquire_single_instance_mutex()
            .map(|raw_handle| SingleInstanceGuard { raw_handle })
    }
    #[cfg(not(target_os = "windows"))]
    {
        Some(SingleInstanceGuard {})
    }
}

#[cfg(target_os = "macos")]
mod macos_impl {
    #![allow(unsafe_code)]

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }

    pub fn is_accessibility_trusted() -> bool {
        // SAFETY: `AXIsProcessTrusted` takes no arguments and returns a C boolean
        // indicating whether the current process has macOS Accessibility trust.
        unsafe { AXIsProcessTrusted() }
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    #![allow(unsafe_code)]

    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};

    use clipboardx_model::{ForegroundWindowToken, PlatformError};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT,
        RECT, WPARAM,
    };
    use windows::Win32::Graphics::Dwm::{
        DWM_WINDOW_CORNER_PREFERENCE, DWMNCRENDERINGPOLICY, DWMNCRP_DISABLED, DWMWA_BORDER_COLOR,
        DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, CreateRoundRectRgn, GetMonitorInfoW, HRGN, MONITOR_DEFAULTTONEAREST,
        MONITORINFO, MonitorFromPoint, MonitorFromWindow, SetWindowRgn,
    };
    use windows::Win32::System::DataExchange::{
        IsClipboardFormatAvailable, RegisterClipboardFormatW,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Memory::{
        SETPROCESSWORKINGSETSIZEEX_FLAGS, SetProcessWorkingSetSizeEx,
    };
    use windows::Win32::System::Threading::{
        CreateMutexW, GetCurrentProcess, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetActiveWindow, GetAsyncKeyState, ReleaseCapture, VK_CONTROL, VK_LBUTTON, VK_LWIN,
        VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, EnumWindows, GUITHREADINFO, GWL_EXSTYLE, GWLP_WNDPROC,
        GetClientRect, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongPtrW,
        GetWindowRect, GetWindowThreadProcessId, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION,
        HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HTTRANSPARENT, HWND_NOTOPMOST, HWND_TOPMOST,
        ICON_BIG, ICON_SMALL, IMAGE_ICON, IsIconic, IsWindow, IsWindowVisible, LR_DEFAULTSIZE,
        LR_SHARED, LoadImageW, MA_NOACTIVATE, MINMAXINFO, PostMessageW, SW_HIDE, SW_RESTORE,
        SW_SHOW, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
        SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_GETMINMAXINFO,
        WM_MOUSEACTIVATE, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_SETICON, WM_SIZE, WM_SIZING, WNDPROC,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };
    use windows::core::{BOOL, PCWSTR, PWSTR};

    use super::{ActiveWindowInfo, HoverPopupPlacement, WindowResizeEdge};

    static OWN_WINDOW_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRAY_POPUP_HWND: AtomicIsize = AtomicIsize::new(0);
    static HOVER_PREVIEW_HWND: AtomicIsize = AtomicIsize::new(0);
    static CONFIGURED_PREVIEW_HWND: AtomicIsize = AtomicIsize::new(0);
    static PREVIEW_SUBCLASSED_HWND: AtomicIsize = AtomicIsize::new(0);
    static PREVIEW_ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static PREVIEW_CARD_REL_L: AtomicI32 = AtomicI32::new(0);
    static PREVIEW_CARD_REL_T: AtomicI32 = AtomicI32::new(0);
    static PREVIEW_CARD_REL_R: AtomicI32 = AtomicI32::new(0);
    static PREVIEW_CARD_REL_B: AtomicI32 = AtomicI32::new(0);
    static PREVIEW_CARD_RADIUS_PHYS: AtomicI32 = AtomicI32::new(10);
    static SUBCLASSED_HWND: AtomicIsize = AtomicIsize::new(0);
    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static SHADOW_MARGIN_PHYS: AtomicI32 = AtomicI32::new(0);
    static CORNER_RADIUS_PHYS: AtomicI32 = AtomicI32::new(0);
    /// Window size `(w << 32 | h)` the visual clip region was made for; 0 when none is set.
    static CLIP_REGION_SIZE: AtomicIsize = AtomicIsize::new(0);
    /// Set while the user drags a resize edge (`WM_SIZING` seen in the current size/move loop).
    static USER_SIZING: AtomicBool = AtomicBool::new(false);
    /// Visual size `(w << 32 | h)` left by the last finished user resize; 0 when consumed.
    static USER_RESIZED_SIZE: AtomicIsize = AtomicIsize::new(0);
    /// Extra physical pixels kept around the visible body so hover glow is not cut hard.
    const CLIP_REGION_ALLOWANCE_PHYS: i32 = 4;

    fn pack_size(w: i32, h: i32) -> isize {
        ((w as isize) << 32) | (h as isize & 0xFFFF_FFFF)
    }

    fn clear_clip_region(hwnd: HWND) {
        if CLIP_REGION_SIZE.swap(0, Ordering::AcqRel) != 0 {
            // SAFETY: `hwnd` is our live window; a null region removes the window region.
            unsafe {
                let _ = SetWindowRgn(hwnd, None, true);
            }
        }
    }

    pub fn clip_own_window_to_visual(enabled: bool) {
        let Some(hwnd) = resolve_own_hwnd() else {
            return;
        };
        if !enabled {
            clear_clip_region(hwnd);
            return;
        }
        let mut rect = RECT::default();
        // SAFETY: read-only Win32 query on our live window.
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return;
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        let pad = (SHADOW_MARGIN_PHYS.load(Ordering::Acquire) - CLIP_REGION_ALLOWANCE_PHYS).max(0);
        if w <= pad * 2 || h <= pad * 2 {
            return;
        }
        let r = (CORNER_RADIUS_PHYS.load(Ordering::Acquire) + CLIP_REGION_ALLOWANCE_PHYS).max(0);
        // SAFETY: creates a GDI region in window coordinates; `SetWindowRgn` takes ownership of
        // it on success, so it is only freed by the system.
        unsafe {
            let rgn: HRGN = CreateRoundRectRgn(pad, pad, w - pad + 1, h - pad + 1, r * 2, r * 2);
            if rgn.is_invalid() {
                return;
            }
            if SetWindowRgn(hwnd, Some(rgn), true) != 0 {
                CLIP_REGION_SIZE.store(pack_size(w, h), Ordering::Release);
            }
        }
    }

    fn register_format_id(name_utf16: &[u16]) -> u32 {
        // SAFETY: `name_utf16` is a static null-terminated UTF-16 slice valid for the call.
        unsafe { RegisterClipboardFormatW(PCWSTR::from_raw(name_utf16.as_ptr())) }
    }

    pub fn has_confidential_marker() -> bool {
        // Standard Windows clipboard privacy format names (UTF-16 null-terminated).
        const EXCLUDE_MONITOR: &[u16] = &[
            b'E' as u16,
            b'x' as u16,
            b'c' as u16,
            b'l' as u16,
            b'u' as u16,
            b'd' as u16,
            b'e' as u16,
            b'C' as u16,
            b'l' as u16,
            b'i' as u16,
            b'p' as u16,
            b'b' as u16,
            b'o' as u16,
            b'a' as u16,
            b'r' as u16,
            b'd' as u16,
            b'C' as u16,
            b'o' as u16,
            b'n' as u16,
            b't' as u16,
            b'e' as u16,
            b'n' as u16,
            b't' as u16,
            b'F' as u16,
            b'r' as u16,
            b'o' as u16,
            b'm' as u16,
            b'M' as u16,
            b'o' as u16,
            b'n' as u16,
            b'i' as u16,
            b't' as u16,
            b'o' as u16,
            b'r' as u16,
            b'P' as u16,
            b'r' as u16,
            b'o' as u16,
            b'c' as u16,
            b'e' as u16,
            b's' as u16,
            b's' as u16,
            b'i' as u16,
            b'n' as u16,
            b'g' as u16,
            0,
        ];
        const VIEWER_IGNORE: &[u16] = &[
            b'C' as u16,
            b'l' as u16,
            b'i' as u16,
            b'p' as u16,
            b'b' as u16,
            b'o' as u16,
            b'a' as u16,
            b'r' as u16,
            b'd' as u16,
            b' ' as u16,
            b'V' as u16,
            b'i' as u16,
            b'e' as u16,
            b'w' as u16,
            b'e' as u16,
            b'r' as u16,
            b' ' as u16,
            b'I' as u16,
            b'g' as u16,
            b'n' as u16,
            b'o' as u16,
            b'r' as u16,
            b'e' as u16,
            0,
        ];

        for fmt in [
            register_format_id(EXCLUDE_MONITOR),
            register_format_id(VIEWER_IGNORE),
        ] {
            if fmt != 0 {
                // SAFETY: `IsClipboardFormatAvailable` takes an integer clipboard format ID
                // and performs a thread-safe OS query without opening the clipboard.
                let available = unsafe { IsClipboardFormatAvailable(fmt).is_ok() };
                if available {
                    return true;
                }
            }
        }
        false
    }

    pub fn active_window_info() -> ActiveWindowInfo {
        // SAFETY: `GetForegroundWindow` returns the current foreground HWND or null.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return ActiveWindowInfo {
                app_name: None,
                app_id: None,
            };
        }

        let mut pid: u32 = 0;
        // SAFETY: `hwnd` is a valid foreground handle and `pid` is a mutable stack u32.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return ActiveWindowInfo {
                app_name: None,
                app_id: None,
            };
        }

        // SAFETY: Requests read-only limited process information for `pid`.
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return ActiveWindowInfo {
                app_name: None,
                app_id: None,
            };
        };

        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        // SAFETY: `handle` is an open process handle and `buf` is a writable UTF-16 buffer of `len`.
        let ok = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR::from_raw(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok()
        };
        // SAFETY: `handle` must be closed once queried.
        let _ = unsafe { CloseHandle(handle) };

        if !ok || len == 0 {
            return ActiveWindowInfo {
                app_name: None,
                app_id: None,
            };
        }

        let exe_path = String::from_utf16_lossy(&buf[..len as usize]);
        let app_name = Path::new(&exe_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_owned);

        ActiveWindowInfo {
            app_name,
            app_id: Some(exe_path),
        }
    }

    pub fn capture_foreground_hwnd() -> Option<ForegroundWindowToken> {
        // SAFETY: `GetForegroundWindow` safely returns the current foreground HWND.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            None
        } else {
            Some(ForegroundWindowToken(hwnd.0 as isize))
        }
    }

    pub fn restore_foreground_hwnd(token: ForegroundWindowToken) -> Result<(), PlatformError> {
        let hwnd = HWND(token.0 as *mut core::ffi::c_void);
        if hwnd.0.is_null() {
            return Err(PlatformError::Window("invalid null HWND token".to_owned()));
        }

        // SAFETY: `hwnd` came from a valid `GetForegroundWindow` call; Win32 handles stale
        // window handles safely by returning FALSE if the window no longer exists.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if !SetForegroundWindow(hwnd).as_bool() {
                return Err(PlatformError::Window(
                    "SetForegroundWindow returned false".to_owned(),
                ));
            }
        }
        Ok(())
    }

    pub fn is_modifier_held(hotkey_spec: &str) -> bool {
        let upper = hotkey_spec.to_ascii_uppercase();
        let mut required_vks = Vec::new();
        for part in upper.split('+') {
            match part.trim() {
                "ALT" | "OPTION" => required_vks.push(VK_MENU.0 as i32),
                "CTRL" | "CONTROL" => required_vks.push(VK_CONTROL.0 as i32),
                "SHIFT" => required_vks.push(VK_SHIFT.0 as i32),
                "WIN" | "SUPER" | "CMD" => {
                    // Either left or right Windows key satisfies Super.
                    let held = is_vk_down(VK_LWIN.0 as i32) || is_vk_down(VK_RWIN.0 as i32);
                    if !held {
                        return false;
                    }
                }
                _ => {}
            }
        }

        if required_vks.is_empty() && !upper.contains("WIN") && !upper.contains("SUPER") {
            return false;
        }
        required_vks.into_iter().all(is_vk_down)
    }

    fn is_vk_down(vk: i32) -> bool {
        // SAFETY: `GetAsyncKeyState` takes a Win32 virtual-key code and checks the MSB down bit.
        let state = unsafe { GetAsyncKeyState(vk) };
        (state as u16 & 0x8000) != 0
    }

    pub fn are_any_modifiers_held() -> bool {
        [
            VK_MENU.0 as i32,
            VK_SHIFT.0 as i32,
            VK_CONTROL.0 as i32,
            VK_LWIN.0 as i32,
            VK_RWIN.0 as i32,
        ]
        .into_iter()
        .any(is_vk_down)
    }

    fn is_substantial_visible_hwnd(hwnd: HWND) -> Option<i64> {
        // SAFETY: `IsWindow`, `IsWindowVisible`, and `GetWindowRect` are read-only Win32 queries.
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() {
                return None;
            }
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                return None;
            }
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w >= 30 && h >= 30 {
                Some(i64::from(w) * i64::from(h))
            } else {
                None
            }
        }
    }

    pub fn remember_own_window_hwnd() {
        let cached = OWN_WINDOW_HWND.load(Ordering::Acquire);
        if cached != 0 {
            let cached_hwnd = HWND(cached as *mut core::ffi::c_void);
            if is_substantial_visible_hwnd(cached_hwnd).is_some() {
                return;
            }
            OWN_WINDOW_HWND.store(0, Ordering::Release);
        }

        let preview_raw = HOVER_PREVIEW_HWND.load(Ordering::Acquire);
        let tray_raw = TRAY_POPUP_HWND.load(Ordering::Acquire);
        let self_pid = std::process::id();

        // SAFETY: Queries the active/foreground window of the current process and validates
        // process ownership via `GetWindowThreadProcessId` before caching the HWND.
        unsafe {
            let mut hwnd = GetActiveWindow();
            if hwnd.0.is_null() {
                hwnd = GetForegroundWindow();
            }
            if !hwnd.0.is_null() {
                let raw = hwnd.0 as isize;
                if raw != preview_raw && raw != tray_raw {
                    let mut pid: u32 = 0;
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    if pid == self_pid && is_substantial_visible_hwnd(hwnd).is_some() {
                        OWN_WINDOW_HWND.store(raw, Ordering::Release);
                        return;
                    }
                }
            }
        }

        // Fallback when launched or woken behind an elevated window / Windows ForegroundLock:
        // enumerate visible top-level windows of our own process and pick the main panel HWND.
        struct MainFinder {
            self_pid: u32,
            exclude_a: isize,
            exclude_b: isize,
            best_hwnd: isize,
            best_area: i64,
        }

        unsafe extern "system" fn enum_main(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to the stack-pinned `MainFinder` for the duration of `EnumWindows`.
            let finder = unsafe { &mut *(lparam.0 as *mut MainFinder) };
            let raw = hwnd.0 as isize;
            if raw == finder.exclude_a || raw == finder.exclude_b {
                return BOOL(1);
            }
            let mut pid: u32 = 0;
            // SAFETY: `pid` is a valid stack mutable u32.
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if pid != finder.self_pid {
                return BOOL(1);
            }
            if let Some(area) = is_substantial_visible_hwnd(hwnd)
                && area > finder.best_area
            {
                finder.best_area = area;
                finder.best_hwnd = raw;
            }
            BOOL(1)
        }

        let mut finder = MainFinder {
            self_pid,
            exclude_a: preview_raw,
            exclude_b: tray_raw,
            best_hwnd: 0,
            best_area: 0,
        };
        // SAFETY: `enum_main` executes synchronously while `finder` lives on the stack.
        let _ = unsafe {
            EnumWindows(
                Some(enum_main),
                LPARAM(&mut finder as *mut MainFinder as isize),
            )
        };
        if finder.best_hwnd != 0 {
            OWN_WINDOW_HWND.store(finder.best_hwnd, Ordering::Release);
        }
    }

    pub fn is_own_process_foreground() -> bool {
        // SAFETY: `GetForegroundWindow` and `GetWindowThreadProcessId` are read-only Win32 queries.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let is_own = pid == std::process::id();
            if is_own && OWN_WINDOW_HWND.load(Ordering::Acquire) == 0 {
                let raw = hwnd.0 as isize;
                if raw != HOVER_PREVIEW_HWND.load(Ordering::Acquire)
                    && raw != TRAY_POPUP_HWND.load(Ordering::Acquire)
                    && is_substantial_visible_hwnd(hwnd).is_some()
                {
                    OWN_WINDOW_HWND.store(raw, Ordering::Release);
                }
            }
            is_own
        }
    }

    fn resolve_own_hwnd() -> Option<HWND> {
        let raw = OWN_WINDOW_HWND.load(Ordering::Acquire);
        if raw == 0 {
            remember_own_window_hwnd();
        }
        let raw = OWN_WINDOW_HWND.load(Ordering::Acquire);
        if raw == 0 {
            return None;
        }
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        // SAFETY: `IsWindow` safely validates whether a cached HWND still refers to a live window.
        if unsafe { IsWindow(Some(hwnd)).as_bool() } {
            Some(hwnd)
        } else {
            OWN_WINDOW_HWND.store(0, Ordering::Release);
            None
        }
    }

    fn point_inside_visual_rounded_rect(rect: &RECT, screen_x: i32, screen_y: i32) -> bool {
        let margin = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0);
        let left = rect.left + margin;
        let top = rect.top + margin;
        let right = rect.right - margin;
        let bottom = rect.bottom - margin;
        if right <= left || bottom <= top {
            return true;
        }
        if screen_x < left || screen_x >= right || screen_y < top || screen_y >= bottom {
            return false;
        }
        let w = right - left;
        let h = bottom - top;
        let r = CORNER_RADIUS_PHYS
            .load(Ordering::Acquire)
            .clamp(0, (w / 2).min(h / 2));
        if r <= 0 {
            return true;
        }
        let lx = screen_x - left;
        let ly = screen_y - top;
        let dx = if lx < r {
            r - lx
        } else if lx >= w - r {
            lx - (w - r) + 1
        } else {
            0
        };
        let dy = if ly < r {
            r - ly
        } else if ly >= h - r {
            ly - (h - r) + 1
        } else {
            0
        };
        if dx == 0 || dy == 0 {
            return true;
        }
        (i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy))
            <= (i64::from(r) * i64::from(r))
    }

    unsafe extern "system" fn shadow_passthrough_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_ERASEBKGND {
            // Suppress GDI background erase on our DirectX-rendered transparent window to prevent
            // white/black flashes and GDI-DWM synchronization stalls during resize/morph.
            return LRESULT(1);
        }
        if msg == WM_SIZE {
            // Any resize away from the clipped capsule size drops the clip region, so the
            // expanding panel is never cut to capsule size.
            let made_for = CLIP_REGION_SIZE.load(Ordering::Acquire);
            if made_for != 0 {
                let mut rect = RECT::default();
                // SAFETY: read-only Win32 query on the live `hwnd`.
                let now = if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() } {
                    pack_size(rect.right - rect.left, rect.bottom - rect.top)
                } else {
                    0
                };
                if now != made_for {
                    clear_clip_region(hwnd);
                }
            }
        }
        if msg == WM_SIZING {
            USER_SIZING.store(true, Ordering::Release);
        }
        if msg == WM_EXITSIZEMOVE && USER_SIZING.swap(false, Ordering::AcqRel) {
            let mut rect = RECT::default();
            // SAFETY: read-only Win32 query on the live `hwnd`.
            if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() } {
                let pad = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0) * 2;
                let (nc_w, nc_h) = non_client_size_delta(hwnd);
                let w = rect.right - rect.left - pad - nc_w;
                let h = rect.bottom - rect.top - pad - nc_h;
                if w > 0 && h > 0 {
                    USER_RESIZED_SIZE.store(pack_size(w, h), Ordering::Release);
                }
            }
        }
        if msg == WM_GETMINMAXINFO && lparam.0 != 0 {
            // SAFETY: For `WM_GETMINMAXINFO`, Win32 passes a valid mutable `MINMAXINFO` pointer in `lparam`.
            // Lowering `ptMinTrackSize` allows the borderless window to shrink down to the 38x58 mini-capsule
            // without passing `SWP_NOSENDCHANGING` (which would suppress `WM_WINDOWPOSCHANGING` / `WM_SIZE`).
            let mmi = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
            mmi.ptMinTrackSize.x = 32;
            mmi.ptMinTrackSize.y = 32;
            return LRESULT(0);
        }
        if msg == WM_NCHITTEST {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rect = RECT::default();
            // SAFETY: `GetWindowRect` is a read-only Win32 query on the live `hwnd`.
            if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() }
                && !point_inside_visual_rounded_rect(&rect, sx, sy)
            {
                return LRESULT(HTTRANSPARENT as isize);
            }
        }
        let orig_ptr = ORIG_WNDPROC.load(Ordering::Acquire);
        if orig_ptr != 0 {
            // SAFETY: `orig_ptr` was returned by `SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ...)`
            // for this exact window class and remains valid for the window's lifetime.
            let orig: WNDPROC = unsafe { std::mem::transmute(orig_ptr) };
            unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) }
        } else {
            // SAFETY: Fallback to standard Win32 default window procedure.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }

    /// Disables OS DWM non-client shadow, Win11 system 8px rounding, and Win11 1px rectangular
    /// window border (`DWMWA_COLOR_NONE = 0xFFFFFFFE`) so custom diffused GPUI shadows fade to
    /// pure zero-alpha with no rectangular outer box artifact.
    unsafe fn suppress_dwm_frame_and_shadow(hwnd: HWND) {
        const DWM_COLOR_NONE: u32 = 0xFFFF_FFFE;
        let nc_policy: DWMNCRENDERINGPOLICY = DWMNCRP_DISABLED;
        // SAFETY: `hwnd` is a live window of this process; stack attribute pointers match sizes.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                (&nc_policy as *const DWMNCRENDERINGPOLICY).cast(),
                std::mem::size_of::<DWMNCRENDERINGPOLICY>() as u32,
            );
            let corner_pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner_pref as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
                std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&DWM_COLOR_NONE as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    pub fn configure_custom_shadow_window(phys_shadow_margin: i32, phys_corner_radius: i32) {
        SHADOW_MARGIN_PHYS.store(phys_shadow_margin.max(0), Ordering::Release);
        CORNER_RADIUS_PHYS.store(phys_corner_radius.max(0), Ordering::Release);
        let Some(hwnd) = resolve_own_hwnd() else {
            return;
        };
        let hwnd_raw = hwnd.0 as isize;
        if SUBCLASSED_HWND.load(Ordering::Acquire) == hwnd_raw {
            return;
        }

        // SAFETY: `hwnd` was validated by `IsWindow`; disables DWM non-client shadow/border/rounding
        // and chains `GWLP_WNDPROC` once per HWND for shadow hit-test passthrough.
        unsafe {
            suppress_dwm_frame_and_shadow(hwnd);
            let prev = SetWindowLongPtrW(
                hwnd,
                GWLP_WNDPROC,
                shadow_passthrough_wndproc as *const () as usize as isize,
            );
            if prev != 0 && prev != (shadow_passthrough_wndproc as *const () as usize as isize) {
                ORIG_WNDPROC.store(prev, Ordering::Release);
                SUBCLASSED_HWND.store(hwnd_raw, Ordering::Release);
            }

            // Bind the embedded exe icon resource (ID 1 generated by winresource) to the live HWND
            // so Alt+Tab and window switchers display the brand icon.
            if let Ok(hmod) = GetModuleHandleW(None)
                && let Ok(hicon) = LoadImageW(
                    Some(hmod.into()),
                    PCWSTR(std::ptr::without_provenance::<u16>(1)),
                    IMAGE_ICON,
                    0,
                    0,
                    LR_DEFAULTSIZE | LR_SHARED,
                )
            {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(hicon.0 as isize)),
                );
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(hicon.0 as isize)),
                );
            }
        }
    }

    pub fn reset_transient_popup_hwnd() {
        TRAY_POPUP_HWND.store(0, Ordering::Release);
    }

    pub fn configure_transient_popup_window(
        phys_anchor_x: i32,
        phys_anchor_y: i32,
        phys_visual_w: i32,
        phys_visual_h: i32,
        phys_shadow_margin: i32,
    ) {
        let self_pid = std::process::id();
        let main_raw = OWN_WINDOW_HWND.load(Ordering::Acquire);
        let preview_raw = HOVER_PREVIEW_HWND.load(Ordering::Acquire);

        // SAFETY: Resolves the freshly opened popup HWND belonging to this process (via active
        // window or `EnumWindows` fallback), disables DWM non-client frame/rounding so custom
        // GPUI shadows render cleanly, and positions beside `(phys_anchor_x, phys_anchor_y)`.
        unsafe {
            let mut hwnd = GetActiveWindow();
            let mut valid = false;
            if !hwnd.0.is_null() {
                let raw = hwnd.0 as isize;
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid == self_pid && raw != main_raw && raw != preview_raw {
                    valid = true;
                }
            }
            if !valid {
                struct PopupFinder {
                    self_pid: u32,
                    main_raw: isize,
                    preview_raw: isize,
                    found: isize,
                }
                unsafe extern "system" fn enum_popup(h: HWND, lp: LPARAM) -> BOOL {
                    // SAFETY: `lp` points to stack-pinned `PopupFinder` during `EnumWindows`.
                    let f = unsafe { &mut *(lp.0 as *mut PopupFinder) };
                    let raw = h.0 as isize;
                    if raw == f.main_raw || raw == f.preview_raw {
                        return BOOL(1);
                    }
                    let mut pid: u32 = 0;
                    // SAFETY: `pid` is a valid stack mutable u32.
                    unsafe {
                        GetWindowThreadProcessId(h, Some(&mut pid));
                    }
                    if pid == f.self_pid && is_substantial_visible_hwnd(h).is_some() {
                        f.found = raw;
                        return BOOL(0);
                    }
                    BOOL(1)
                }
                let mut finder = PopupFinder {
                    self_pid,
                    main_raw,
                    preview_raw,
                    found: 0,
                };
                let _ = EnumWindows(
                    Some(enum_popup),
                    LPARAM(&mut finder as *mut PopupFinder as isize),
                );
                if finder.found == 0 {
                    return;
                }
                hwnd = HWND(finder.found as *mut core::ffi::c_void);
            }
            TRAY_POPUP_HWND.store(hwnd.0 as isize, Ordering::Release);
            suppress_dwm_frame_and_shadow(hwnd);

            let shadow_pad = phys_shadow_margin.max(0);
            let (nc_w, nc_h) = non_client_size_delta(hwnd);
            let vis_w = phys_visual_w.max(120);
            let vis_h = phys_visual_h.max(80);
            let total_w = vis_w + shadow_pad * 2 + nc_w;
            let total_h = vis_h + shadow_pad * 2 + nc_h;

            let pt = POINT {
                x: phys_anchor_x,
                y: phys_anchor_y,
            };
            let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (vis_x, vis_y) = if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let work = info.rcWork;
                let gap = 8;
                // Prefer opening upward above the bottom taskbar; fall back downward if near top.
                let preferred_y = if phys_anchor_y - vis_h - gap >= work.top {
                    phys_anchor_y - vis_h - gap
                } else {
                    phys_anchor_y + gap
                };
                let preferred_x = phys_anchor_x - vis_w / 2;
                let min_x = work.left + gap;
                let max_x = (work.right - vis_w - gap).max(min_x);
                let min_y = work.top + gap;
                let max_y = (work.bottom - vis_h - gap).max(min_y);
                (
                    preferred_x.clamp(min_x, max_x),
                    preferred_y.clamp(min_y, max_y),
                )
            } else {
                (phys_anchor_x - vis_w, phys_anchor_y - vis_h)
            };

            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                vis_x - shadow_pad,
                vis_y - shadow_pad,
                total_w,
                total_h,
                SWP_NOOWNERZORDER,
            );
        }
    }

    pub fn is_cursor_over_own_window() -> Option<bool> {
        let hwnd = resolve_own_hwnd()?;
        // SAFETY: `hwnd` was validated by `IsWindow`; `GetCursorPos` and `GetWindowRect`
        // are read-only Win32 queries populating stack structs. Returns `None` if `GetCursorPos`
        // is blocked by UIPI so callers fall back to GPUI's native `WM_MOUSEMOVE` hover tracking.
        unsafe {
            let mut pt = POINT::default();
            let mut rect = RECT::default();
            if GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok() {
                Some(point_inside_visual_rounded_rect(&rect, pt.x, pt.y))
            } else {
                None
            }
        }
    }

    pub fn take_user_resized_visual_size() -> Option<(i32, i32)> {
        let packed = USER_RESIZED_SIZE.swap(0, Ordering::AcqRel);
        if packed == 0 {
            return None;
        }
        Some(((packed >> 32) as i32, (packed & 0xFFFF_FFFF) as i32))
    }

    pub fn own_window_visual_rect() -> Option<(i32, i32, i32, i32)> {
        let hwnd = resolve_own_hwnd()?;
        let shadow_pad = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0);
        let (nc_w, nc_h) = non_client_size_delta(hwnd);
        let mut rect = RECT::default();
        // SAFETY: `hwnd` was validated by `IsWindow`; `GetWindowRect` populates `rect`.
        if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() } {
            Some((
                rect.left + shadow_pad,
                rect.top + shadow_pad,
                rect.right - shadow_pad - nc_w,
                rect.bottom - shadow_pad - nc_h,
            ))
        } else {
            None
        }
    }

    pub fn cursor_screen_y() -> Option<i32> {
        let mut pt = POINT::default();
        // SAFETY: `GetCursorPos` writes into a stack `POINT`.
        if unsafe { GetCursorPos(&mut pt).is_ok() } {
            Some(pt.y)
        } else {
            None
        }
    }

    pub fn foreground_caret_screen_rect() -> Option<(i32, i32, i32, i32)> {
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `GetGUIThreadInfo(0, ..)` fills a stack `GUITHREADINFO` for the foreground
        // thread; `cbSize` is initialized as the API requires.
        if unsafe { GetGUIThreadInfo(0, &mut info) }.is_err() {
            return None;
        }
        let caret_hwnd = info.hwndCaret;
        if caret_hwnd.0.is_null() {
            return None;
        }
        let rc = info.rcCaret;
        let mut top_left = POINT {
            x: rc.left,
            y: rc.top,
        };
        let mut bottom_right = POINT {
            x: rc.right,
            y: rc.bottom,
        };
        // SAFETY: `caret_hwnd` comes from the OS for the live foreground thread; `ClientToScreen`
        // only converts the two stack points from client to screen coordinates.
        let ok = unsafe {
            ClientToScreen(caret_hwnd, &mut top_left).as_bool()
                && ClientToScreen(caret_hwnd, &mut bottom_right).as_bool()
        };
        if !ok {
            return None;
        }
        Some((
            top_left.x,
            top_left.y,
            bottom_right.x.max(top_left.x + 1),
            bottom_right.y.max(top_left.y + 1),
        ))
    }

    pub fn monitor_work_area_at(x: i32, y: i32) -> Option<(i32, i32, i32, i32)> {
        // SAFETY: Read-only Win32 monitor queries for a screen point.
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let w = info.rcWork;
                Some((w.left, w.top, w.right, w.bottom))
            } else {
                None
            }
        }
    }

    pub fn cursor_screen_pos() -> Option<(i32, i32)> {
        let mut pt = POINT::default();
        // SAFETY: `GetCursorPos` writes physical screen cursor coordinates into a stack `POINT`.
        if unsafe { GetCursorPos(&mut pt).is_ok() } {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }

    pub fn is_left_mouse_button_down() -> bool {
        is_vk_down(VK_LBUTTON.0 as i32)
    }

    pub fn is_any_mouse_button_down() -> bool {
        is_vk_down(VK_LBUTTON.0 as i32)
            || is_vk_down(VK_RBUTTON.0 as i32)
            || is_vk_down(VK_MBUTTON.0 as i32)
    }

    pub fn move_own_window_visual_to(phys_visual_x: i32, phys_visual_y: i32) -> bool {
        let Some(hwnd) = resolve_own_hwnd() else {
            return false;
        };
        let shadow_pad = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0);
        // SAFETY: `hwnd` was validated by `IsWindow`; `SetWindowPos` translates the outer window
        // origin without altering size, z-order, or active focus (`SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE`).
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                phys_visual_x - shadow_pad,
                phys_visual_y - shadow_pad,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
            .is_ok()
        }
    }

    pub fn snap_capsule_after_drag(
        phys_margin: i32,
        snap_threshold_phys: i32,
    ) -> Option<(i32, i32, Option<bool>)> {
        let hwnd = resolve_own_hwnd()?;
        let shadow_pad = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0);
        let (nc_w, nc_h) = non_client_size_delta(hwnd);
        let edge_margin = phys_margin.max(0);
        let threshold = snap_threshold_phys.max(0);

        // SAFETY: `hwnd` was validated by `IsWindow`; queries capsule rect and monitor work area,
        // snapping to nearby edges only when within `threshold` and keeping free mid-screen positions intact.
        unsafe {
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                return None;
            }
            let cur_vis_x = rect.left + shadow_pad;
            let cur_vis_y = rect.top + shadow_pad;
            let vis_w = (rect.right - rect.left - shadow_pad * 2 - nc_w).max(24);
            let vis_h = (rect.bottom - rect.top - shadow_pad * 2 - nc_h).max(24);

            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return Some((cur_vis_x, cur_vis_y, None));
            }
            let work = info.rcWork;
            let min_x = work.left + edge_margin;
            let max_x = (work.right - vis_w - edge_margin).max(min_x);
            let min_y = work.top + edge_margin;
            let max_y = (work.bottom - vis_h - edge_margin).max(min_y);

            let (snapped_x, snapped_y, docked_right) = if threshold > 0 {
                let clamped_x = cur_vis_x.clamp(min_x, max_x);
                let clamped_y = cur_vis_y.clamp(min_y, max_y);
                let dist_left = (clamped_x - min_x).abs();
                let dist_right = (max_x - clamped_x).abs();
                let (sx, docked) = if dist_right <= threshold && dist_right <= dist_left {
                    (max_x, Some(true))
                } else if dist_left <= threshold {
                    (min_x, Some(false))
                } else {
                    (clamped_x, None)
                };
                let dist_top = (clamped_y - min_y).abs();
                let dist_bottom = (max_y - clamped_y).abs();
                let sy = if dist_top <= threshold && dist_top <= dist_bottom {
                    min_y
                } else if dist_bottom <= threshold {
                    max_y
                } else {
                    clamped_y
                };
                (sx, sy, docked)
            } else {
                let safe_x = cur_vis_x.clamp(work.left, (work.right - vis_w).max(work.left));
                let safe_y = cur_vis_y.clamp(work.top, (work.bottom - vis_h).max(work.top));
                let docked = if (safe_x - max_x).abs() <= 3 {
                    Some(true)
                } else if (safe_x - min_x).abs() <= 3 {
                    Some(false)
                } else {
                    None
                };
                (safe_x, safe_y, docked)
            };

            if snapped_x != cur_vis_x || snapped_y != cur_vis_y {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    snapped_x - shadow_pad,
                    snapped_y - shadow_pad,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
            Some((snapped_x, snapped_y, docked_right))
        }
    }

    pub fn own_window_monitor_work_area() -> Option<(i32, i32, i32, i32)> {
        let hwnd = resolve_own_hwnd()?;
        // SAFETY: Read-only Win32 monitor query for the validated `hwnd`.
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let w = info.rcWork;
                Some((w.left, w.top, w.right, w.bottom))
            } else {
                None
            }
        }
    }

    pub fn apply_own_window_visual_bounds(
        phys_vis_x: i32,
        phys_vis_y: i32,
        phys_vis_w: i32,
        phys_vis_h: i32,
        topmost: Option<bool>,
    ) -> bool {
        let Some(hwnd) = resolve_own_hwnd() else {
            return false;
        };
        let shadow_pad = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0);
        let (nc_w, nc_h) = non_client_size_delta(hwnd);
        let total_w = phys_vis_w.max(24) + shadow_pad * 2 + nc_w;
        let total_h = phys_vis_h.max(24) + shadow_pad * 2 + nc_h;
        let z_order = topmost.map(|top| if top { HWND_TOPMOST } else { HWND_NOTOPMOST });
        let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOCOPYBITS;
        if z_order.is_none() {
            flags |= SWP_NOZORDER;
        }
        // SAFETY: `hwnd` was validated by `IsWindow`; atomically updates outer window position and size.
        unsafe {
            SetWindowPos(
                hwnd,
                z_order,
                phys_vis_x - shadow_pad,
                phys_vis_y - shadow_pad,
                total_w,
                total_h,
                flags,
            )
            .is_ok()
        }
    }

    pub fn hide_hover_preview_popup() {
        let cached = HOVER_PREVIEW_HWND.load(Ordering::Acquire);
        if cached == 0 {
            return;
        }
        let hwnd = HWND(cached as *mut core::ffi::c_void);
        // SAFETY: `IsWindow` validates the cached HWND before hiding it via `ShowWindow(SW_HIDE)`.
        unsafe {
            if IsWindow(Some(hwnd)).as_bool() {
                let _ = ShowWindow(hwnd, SW_HIDE);
            } else {
                HOVER_PREVIEW_HWND.store(0, Ordering::Release);
            }
        }
    }

    pub fn reset_hover_preview_popup_hwnd() {
        HOVER_PREVIEW_HWND.store(0, Ordering::Release);
        CONFIGURED_PREVIEW_HWND.store(0, Ordering::Release);
        PREVIEW_SUBCLASSED_HWND.store(0, Ordering::Release);
    }

    fn point_inside_preview_card_rect(rect: &RECT, screen_x: i32, screen_y: i32) -> bool {
        let rel_l = PREVIEW_CARD_REL_L.load(Ordering::Acquire);
        let rel_t = PREVIEW_CARD_REL_T.load(Ordering::Acquire);
        let rel_r = PREVIEW_CARD_REL_R.load(Ordering::Acquire);
        let rel_b = PREVIEW_CARD_REL_B.load(Ordering::Acquire);
        let left = rect.left + rel_l;
        let top = rect.top + rel_t;
        let right = rect.left + rel_r;
        let bottom = rect.top + rel_b;
        if right <= left || bottom <= top {
            return false;
        }
        if screen_x < left || screen_x >= right || screen_y < top || screen_y >= bottom {
            return false;
        }
        let w = right - left;
        let h = bottom - top;
        let r = PREVIEW_CARD_RADIUS_PHYS
            .load(Ordering::Acquire)
            .clamp(0, (w / 2).min(h / 2));
        if r <= 0 {
            return true;
        }
        let lx = screen_x - left;
        let ly = screen_y - top;
        let dx = if lx < r {
            r - lx
        } else if lx >= w - r {
            lx - (w - r) + 1
        } else {
            0
        };
        let dy = if ly < r {
            r - ly
        } else if ly >= h - r {
            ly - (h - r) + 1
        } else {
            0
        };
        if dx == 0 || dy == 0 {
            return true;
        }
        (i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy))
            <= (i64::from(r) * i64::from(r))
    }

    unsafe extern "system" fn preview_passthrough_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_ERASEBKGND {
            return LRESULT(1);
        }
        if msg == WM_MOUSEACTIVATE {
            // Never activate the hover preview window when clicking inline copy buttons or
            // scrolling so external focus and the main panel's focus state remain untouched.
            return LRESULT(MA_NOACTIVATE as isize);
        }
        if msg == WM_NCHITTEST {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rect = RECT::default();
            // SAFETY: `GetWindowRect` is a read-only Win32 query on the live preview `hwnd`.
            if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() }
                && !point_inside_preview_card_rect(&rect, sx, sy)
            {
                return LRESULT(HTTRANSPARENT as isize);
            }
        }
        let orig_ptr = PREVIEW_ORIG_WNDPROC.load(Ordering::Acquire);
        if orig_ptr != 0 {
            // SAFETY: `orig_ptr` was returned by `SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ...)`
            // for this preview window and remains valid for the window's lifetime.
            let orig: WNDPROC = unsafe { std::mem::transmute(orig_ptr) };
            unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) }
        } else {
            // SAFETY: Fallback to standard Win32 default window procedure.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }

    pub fn is_cursor_over_hover_preview() -> Option<bool> {
        let cached = HOVER_PREVIEW_HWND.load(Ordering::Acquire);
        if cached == 0 {
            return Some(false);
        }
        let hwnd = HWND(cached as *mut core::ffi::c_void);
        // SAFETY: Validates `hwnd` and visibility before querying cursor and window rects.
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() {
                return Some(false);
            }
            let mut pt = POINT::default();
            let mut rect = RECT::default();
            if GetCursorPos(&mut pt).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok() {
                Some(point_inside_preview_card_rect(&rect, pt.x, pt.y))
            } else {
                None
            }
        }
    }

    pub fn local_utc_offset_seconds() -> i32 {
        let mut tzi = TIME_ZONE_INFORMATION::default();
        // SAFETY: `GetTimeZoneInformation` writes into a valid stack `TIME_ZONE_INFORMATION`.
        let mode = unsafe { GetTimeZoneInformation(&mut tzi) };
        if mode == u32::MAX {
            return 0;
        }
        let bias_minutes = match mode {
            1 => tzi.Bias + tzi.StandardBias,
            2 => tzi.Bias + tzi.DaylightBias,
            _ => tzi.Bias,
        };
        -bias_minutes.saturating_mul(60)
    }

    fn resolve_hover_preview_hwnd() -> Option<HWND> {
        let cached = HOVER_PREVIEW_HWND.load(Ordering::Acquire);
        if cached != 0 {
            let hwnd = HWND(cached as *mut core::ffi::c_void);
            // SAFETY: `IsWindow` validates the cached HWND.
            if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                return Some(hwnd);
            }
            HOVER_PREVIEW_HWND.store(0, Ordering::Release);
        }

        struct Finder {
            self_pid: u32,
            main_hwnd: isize,
            tray_hwnd: isize,
            found: isize,
        }

        unsafe extern "system" fn enum_find(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to the stack-pinned `Finder` for the duration of `EnumWindows`.
            let finder = unsafe { &mut *(lparam.0 as *mut Finder) };
            let raw = hwnd.0 as isize;
            if raw == finder.main_hwnd || raw == finder.tray_hwnd {
                return BOOL(1);
            }
            let mut pid: u32 = 0;
            // SAFETY: `pid` is a valid stack mutable u32.
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if pid == finder.self_pid && is_substantial_visible_hwnd(hwnd).is_some() {
                finder.found = raw;
                return BOOL(0);
            }
            BOOL(1)
        }

        let mut finder = Finder {
            self_pid: std::process::id(),
            main_hwnd: OWN_WINDOW_HWND.load(Ordering::Acquire),
            tray_hwnd: TRAY_POPUP_HWND.load(Ordering::Acquire),
            found: 0,
        };
        // SAFETY: `enum_find` runs synchronously while `finder` lives on the stack.
        let _ =
            unsafe { EnumWindows(Some(enum_find), LPARAM(&mut finder as *mut Finder as isize)) };
        if finder.found != 0 {
            HOVER_PREVIEW_HWND.store(finder.found, Ordering::Release);
            Some(HWND(finder.found as *mut core::ffi::c_void))
        } else {
            None
        }
    }

    pub fn position_hover_preview_popup(placement: HoverPopupPlacement) -> bool {
        let Some(preview_hwnd) = resolve_hover_preview_hwnd() else {
            return true;
        };
        let Some((main_l, main_t, main_r, main_b)) = own_window_visual_rect() else {
            return true;
        };
        let shadow_pad = placement.phys_shadow_margin.max(0);
        let (nc_w, nc_h) = non_client_size_delta(preview_hwnd);
        let canvas_w = placement.phys_canvas_w.max(24);
        let canvas_h = placement.phys_canvas_h.max(24);
        let card_w = placement.phys_card_w.clamp(24, canvas_w);
        let card_h = placement.phys_card_h.clamp(24, canvas_h);
        let card_radius = placement.phys_card_radius.max(0);
        let total_w = canvas_w + shadow_pad * 2 + nc_w;
        let total_h = canvas_h + shadow_pad * 2 + nc_h;
        let gap = placement.gap_phys.max(0);

        // SAFETY: `preview_hwnd` was validated by `IsWindow`; disables DWM frame once per HWND,
        // installs `preview_passthrough_wndproc` (`MA_NOACTIVATE` + card-exact `HTTRANSPARENT`),
        // and positions beside the main panel without stealing focus.
        unsafe {
            let preview_raw = preview_hwnd.0 as isize;
            if CONFIGURED_PREVIEW_HWND.load(Ordering::Acquire) != preview_raw {
                suppress_dwm_frame_and_shadow(preview_hwnd);
                let cur_ex = GetWindowLongPtrW(preview_hwnd, GWL_EXSTYLE);
                let desired_ex = (cur_ex & !(WS_EX_TRANSPARENT.0 as isize))
                    | (WS_EX_NOACTIVATE.0 as isize)
                    | (WS_EX_TOOLWINDOW.0 as isize);
                if desired_ex != cur_ex {
                    let _ = SetWindowLongPtrW(preview_hwnd, GWL_EXSTYLE, desired_ex);
                }
                if PREVIEW_SUBCLASSED_HWND.load(Ordering::Acquire) != preview_raw {
                    let prev = SetWindowLongPtrW(
                        preview_hwnd,
                        GWLP_WNDPROC,
                        preview_passthrough_wndproc as *const () as usize as isize,
                    );
                    if prev != 0
                        && prev != (preview_passthrough_wndproc as *const () as usize as isize)
                    {
                        PREVIEW_ORIG_WNDPROC.store(prev, Ordering::Release);
                        PREVIEW_SUBCLASSED_HWND.store(preview_raw, Ordering::Release);
                    }
                }
                CONFIGURED_PREVIEW_HWND.store(preview_raw, Ordering::Release);
            }

            let main_hwnd = resolve_own_hwnd().unwrap_or(preview_hwnd);
            let monitor = MonitorFromWindow(main_hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let pad_y = (canvas_h - card_h).max(0) / 2;
            let (vis_x, vis_y, on_left) = if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let work = info.rcWork;
                let fits_left = main_l - gap - card_w >= work.left + 4;
                let fits_right = main_r + gap + card_w <= work.right - 4;
                let on_left = fits_left || !fits_right;
                let x = if on_left {
                    // Card is right-aligned (`.justify_end()`) inside `canvas_w`, so placing the
                    // canvas at `main_l - gap - canvas_w` pins the card's right edge at `main_l - gap`.
                    main_l - gap - canvas_w
                } else {
                    // Card is left-aligned (`.justify_start()`) inside `canvas_w`, so placing the
                    // canvas at `main_r + gap` pins the card's left edge at `main_r + gap`.
                    main_r + gap
                };
                let anchor_y = placement.phys_row_center_y.clamp(main_t, main_b);
                let min_vis_y = work.top + 6 - pad_y;
                let max_vis_y = (work.bottom - 6 - pad_y - card_h).max(min_vis_y);
                let y = (anchor_y - canvas_h / 2).clamp(min_vis_y, max_vis_y);
                (x, y, on_left)
            } else {
                (
                    main_l - gap - canvas_w,
                    placement.phys_row_center_y - canvas_h / 2,
                    true,
                )
            };

            let rel_l = if on_left {
                shadow_pad + (canvas_w - card_w)
            } else {
                shadow_pad
            };
            let rel_t = shadow_pad + pad_y;
            PREVIEW_CARD_REL_L.store(rel_l, Ordering::Release);
            PREVIEW_CARD_REL_T.store(rel_t, Ordering::Release);
            PREVIEW_CARD_REL_R.store(rel_l + card_w, Ordering::Release);
            PREVIEW_CARD_REL_B.store(rel_t + card_h, Ordering::Release);
            PREVIEW_CARD_RADIUS_PHYS.store(card_radius, Ordering::Release);

            let target_x = vis_x - shadow_pad;
            let target_y = vis_y - shadow_pad;
            let already_visible = IsWindowVisible(preview_hwnd).as_bool();
            let mut cur_rect = RECT::default();
            let got_rect = GetWindowRect(preview_hwnd, &mut cur_rect).is_ok();
            let same_size = got_rect
                && (cur_rect.right - cur_rect.left) == total_w
                && (cur_rect.bottom - cur_rect.top) == total_h;
            let same_pos = got_rect && cur_rect.left == target_x && cur_rect.top == target_y;
            if !(already_visible && same_size && same_pos) {
                let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOCOPYBITS;
                if same_size {
                    flags |= SWP_NOSIZE;
                }
                if same_pos {
                    flags |= SWP_NOMOVE;
                }
                if already_visible {
                    flags |= SWP_NOZORDER;
                } else {
                    flags |= SWP_SHOWWINDOW;
                }
                let _ = SetWindowPos(
                    preview_hwnd,
                    if already_visible {
                        None
                    } else {
                        Some(HWND_TOPMOST)
                    },
                    target_x,
                    target_y,
                    total_w,
                    total_h,
                    flags,
                );
            }
            on_left
        }
    }

    pub fn own_window_visual_origin() -> Option<(i32, i32)> {
        let hwnd = resolve_own_hwnd()?;
        let shadow_pad = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0);
        let mut rect = RECT::default();
        // SAFETY: `hwnd` was validated by `IsWindow`; `GetWindowRect` populates `rect`.
        if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() } {
            Some((rect.left + shadow_pad, rect.top + shadow_pad))
        } else {
            None
        }
    }

    /// Computes the non-client border delta `(extra_w, extra_h)` between the outer window rect
    /// and the GPUI client canvas rect so `SetWindowPos` always yields an exact client viewport.
    fn non_client_size_delta(hwnd: HWND) -> (i32, i32) {
        let mut wr = RECT::default();
        let mut cr = RECT::default();
        // SAFETY: `hwnd` was validated by `IsWindow`; both queries populate stack `RECT`s.
        if unsafe { GetWindowRect(hwnd, &mut wr).is_ok() && GetClientRect(hwnd, &mut cr).is_ok() } {
            let win_w = (wr.right - wr.left).max(0);
            let win_h = (wr.bottom - wr.top).max(0);
            let cli_w = (cr.right - cr.left).max(0);
            let cli_h = (cr.bottom - cr.top).max(0);
            ((win_w - cli_w).max(0), (win_h - cli_h).max(0))
        } else {
            (0, 0)
        }
    }

    pub fn predict_clamped_visual_origin(
        phys_visual_width: i32,
        phys_visual_height: i32,
        preferred_visual_origin: Option<(i32, i32)>,
        phys_edge_margin: i32,
    ) -> Option<(i32, i32)> {
        let hwnd = resolve_own_hwnd()?;
        let shadow_pad = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0);
        let vis_w = phys_visual_width.max(24);
        let vis_h = phys_visual_height.max(24);
        let edge_margin = phys_edge_margin.max(0);

        // SAFETY: Read-only Win32 queries (`GetWindowRect`, `MonitorFromWindow`, `GetMonitorInfoW`).
        unsafe {
            let mut current_rect = RECT::default();
            if GetWindowRect(hwnd, &mut current_rect).is_err() {
                return None;
            }
            let (base_x, base_y) = preferred_visual_origin.unwrap_or((
                current_rect.left + shadow_pad,
                current_rect.top + shadow_pad,
            ));
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let work = info.rcWork;
                let min_x = work.left + edge_margin;
                let max_x = (work.right - vis_w - edge_margin).max(min_x);
                let min_y = work.top + edge_margin;
                let max_y = (work.bottom - vis_h - edge_margin).max(min_y);
                Some((base_x.clamp(min_x, max_x), base_y.clamp(min_y, max_y)))
            } else {
                Some((base_x, base_y))
            }
        }
    }

    pub fn resize_own_window_clamped(
        phys_visual_width: i32,
        phys_visual_height: i32,
        preferred_visual_origin: Option<(i32, i32)>,
        phys_edge_margin: i32,
    ) -> Option<(i32, i32)> {
        let hwnd = resolve_own_hwnd()?;
        let shadow_pad = SHADOW_MARGIN_PHYS.load(Ordering::Acquire).max(0);
        let (nc_w, nc_h) = non_client_size_delta(hwnd);
        let vis_w = phys_visual_width.max(24);
        let vis_h = phys_visual_height.max(24);
        let total_w = vis_w + shadow_pad * 2 + nc_w;
        let total_h = vis_h + shadow_pad * 2 + nc_h;
        let edge_margin = phys_edge_margin.max(0);

        // SAFETY: `hwnd` was validated by `IsWindow`; queries current monitor work area and
        // updates window bounds atomically via `SetWindowPos` without changing z-order or focus.
        unsafe {
            let mut current_rect = RECT::default();
            if GetWindowRect(hwnd, &mut current_rect).is_err() {
                return None;
            }
            let (base_x, base_y) = preferred_visual_origin.unwrap_or((
                current_rect.left + shadow_pad,
                current_rect.top + shadow_pad,
            ));

            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (vis_x, vis_y) = if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let work = info.rcWork;
                let min_x = work.left + edge_margin;
                let max_x = (work.right - vis_w - edge_margin).max(min_x);
                let min_y = work.top + edge_margin;
                let max_y = (work.bottom - vis_h - edge_margin).max(min_y);
                (base_x.clamp(min_x, max_x), base_y.clamp(min_y, max_y))
            } else {
                (base_x, base_y)
            };

            let _ = SetWindowPos(
                hwnd,
                None,
                vis_x - shadow_pad,
                vis_y - shadow_pad,
                total_w,
                total_h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOCOPYBITS,
            );
            Some((vis_x, vis_y))
        }
    }

    pub fn set_own_window_topmost(topmost: bool) {
        let Some(hwnd) = resolve_own_hwnd() else {
            return;
        };
        let z_insert = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        // SAFETY: `hwnd` was validated by `IsWindow`; flags preserve geometry and avoid focus steal.
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(z_insert),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }

    pub fn bring_own_window_to_front(keep_topmost: bool) {
        let Some(hwnd) = resolve_own_hwnd() else {
            return;
        };
        // SAFETY: `hwnd` was validated by `IsWindow`; restores/shows the window only when needed,
        // promotes z-order without redundant `SetWindowPos` churn, and requests foreground focus.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else if !IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            if !keep_topmost {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_NOTOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }

    pub fn list_running_desktop_apps() -> Vec<String> {
        use std::collections::BTreeSet;

        struct Collector {
            self_pid: u32,
            names: BTreeSet<String>,
        }

        unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: `lparam` points to the stack-pinned `Collector` for the duration of `EnumWindows`.
            let collector = unsafe { &mut *(lparam.0 as *mut Collector) };
            // SAFETY: `IsWindowVisible` & `GetWindowThreadProcessId` are read-only queries on `hwnd`.
            if !unsafe { IsWindowVisible(hwnd).as_bool() } {
                return BOOL(1);
            }
            let mut pid: u32 = 0;
            // SAFETY: `pid` is a valid stack mutable u32.
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if pid == 0 || pid == collector.self_pid {
                return BOOL(1);
            }
            // SAFETY: Request limited read-only query access to inspect executable name.
            let Ok(handle) =
                (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
            else {
                return BOOL(1);
            };
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            // SAFETY: `handle` is open and `buf` holds `len` writable UTF-16 code units.
            let ok = unsafe {
                QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR::from_raw(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
            };
            // SAFETY: Always close the opened process handle before returning.
            let _ = unsafe { CloseHandle(handle) };

            if ok && len > 0 {
                let exe_path = String::from_utf16_lossy(&buf[..len as usize]);
                if let Some(stem) = Path::new(&exe_path).file_stem().and_then(|s| s.to_str()) {
                    let trimmed = stem.trim();
                    if !trimmed.is_empty()
                        && !trimmed.eq_ignore_ascii_case("ApplicationFrameHost")
                        && !trimmed.eq_ignore_ascii_case("TextInputHost")
                        && !trimmed.eq_ignore_ascii_case("ShellExperienceHost")
                        && !trimmed.eq_ignore_ascii_case("explorer")
                    {
                        collector.names.insert(trimmed.to_owned());
                    }
                }
            }
            BOOL(1)
        }

        let mut collector = Collector {
            self_pid: std::process::id(),
            names: BTreeSet::new(),
        };
        // SAFETY: `enum_cb` runs synchronously within `EnumWindows` while `collector` stays pinned on stack.
        let _ = unsafe {
            EnumWindows(
                Some(enum_cb),
                LPARAM(&mut collector as *mut Collector as isize),
            )
        };
        collector.names.into_iter().collect()
    }

    pub fn begin_window_drag() {
        post_nc_lbutton_down(HTCAPTION);
    }

    pub fn trim_process_working_set() {
        // SAFETY: Passing `usize::MAX` (`-1`) for both minimum and maximum working set sizes
        // to `SetProcessWorkingSetSizeEx` on `GetCurrentProcess()` is the documented Win32 API
        // to cooperatively trim idle pages from the current process working set.
        unsafe {
            let _ = SetProcessWorkingSetSizeEx(
                GetCurrentProcess(),
                usize::MAX,
                usize::MAX,
                SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
            );
        }
    }

    pub fn try_acquire_single_instance_mutex() -> Option<isize> {
        let mut name_utf16: Vec<u16> = "Local\\ClipboardX_SingleInstance_v1"
            .encode_utf16()
            .collect();
        name_utf16.push(0);
        // SAFETY: `name_utf16` is a valid null-terminated UTF-16 buffer alive across `CreateMutexW`;
        // `GetLastError()` immediately inspects whether another process already owns the named mutex.
        unsafe {
            let handle = CreateMutexW(None, false, PCWSTR(name_utf16.as_ptr())).ok()?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                None
            } else {
                Some(handle.0 as isize)
            }
        }
    }

    pub fn close_mutex_handle(raw_handle: isize) {
        if raw_handle != 0 {
            // SAFETY: `raw_handle` was returned by `CreateMutexW` and owned uniquely by `SingleInstanceGuard`.
            unsafe {
                let _ = CloseHandle(HANDLE(raw_handle as *mut core::ffi::c_void));
            }
        }
    }

    pub fn begin_window_resize(edge: WindowResizeEdge) {
        let hit_test = match edge {
            WindowResizeEdge::Top => HTTOP,
            WindowResizeEdge::TopRight => HTTOPRIGHT,
            WindowResizeEdge::Right => HTRIGHT,
            WindowResizeEdge::BottomRight => HTBOTTOMRIGHT,
            WindowResizeEdge::Bottom => HTBOTTOM,
            WindowResizeEdge::BottomLeft => HTBOTTOMLEFT,
            WindowResizeEdge::Left => HTLEFT,
            WindowResizeEdge::TopLeft => HTTOPLEFT,
        };
        post_nc_lbutton_down(hit_test);
    }

    fn post_nc_lbutton_down(hit_test: u32) {
        let Some(hwnd) = resolve_own_hwnd() else {
            return;
        };
        // SAFETY: `hwnd` was validated by `resolve_own_hwnd`; `GetCursorPos` reads the cursor;
        // `ReleaseCapture` + `PostMessageW` queues `WM_NCLBUTTONDOWN` asynchronously so GPUI
        // releases its active `App` RefCell borrow before Win32 enters its modal move/resize loop.
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let packed_pos =
                (((pt.y as i16 as u16) as usize) << 16) | ((pt.x as i16 as u16) as usize);
            let _ = ReleaseCapture();
            let _ = PostMessageW(
                Some(hwnd),
                WM_NCLBUTTONDOWN,
                WPARAM(hit_test as usize),
                LPARAM(packed_pos as isize),
            );
        }
    }
}
