//! Window bounds are in virtual-screen pixels, including the non-client frame.
#![allow(unsafe_op_in_unsafe_fn)]

use crate::types::*;
use std::ptr::null_mut;

const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub const WM_DPICHANGED: u32 = 0x02e0;
pub const WM_DISPLAYCHANGE: u32 = 0x007e;
pub const SPI_SETWORKAREA: usize = 0x002f;

#[repr(C)]
struct MonitorInfo {
    size: u32,
    monitor: RECT,
    work: RECT,
    flags: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MonitorFromRect(rect: *const RECT, flags: u32) -> HANDLE;
    fn MonitorFromWindow(hwnd: HWND, flags: u32) -> HANDLE;
    fn GetMonitorInfoW(monitor: HANDLE, info: *mut MonitorInfo) -> BOOL;
    fn GetDpiForSystem() -> u32;
    pub fn IsZoomed(hwnd: HWND) -> BOOL;
    pub fn IsIconic(hwnd: HWND) -> BOOL;
}

pub fn size(rect: RECT) -> SIZE {
    SIZE { cx: rect.right - rect.left, cy: rect.bottom - rect.top }
}

pub fn bounds(x: i32, y: i32, size: SIZE) -> RECT {
    RECT { left: x, top: y, right: x.saturating_add(size.cx), bottom: y.saturating_add(size.cy) }
}

pub unsafe fn window_rect(hwnd: HWND) -> RECT {
    let mut rect = std::mem::zeroed();
    GetWindowRect(hwnd, &mut rect);
    rect
}

unsafe fn work_area(monitor: HANDLE) -> RECT {
    let mut info: MonitorInfo = std::mem::zeroed();
    info.size = std::mem::size_of::<MonitorInfo>() as u32;
    if GetMonitorInfoW(monitor, &mut info) != 0 {
        info.work
    } else {
        RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) }
    }
}

pub unsafe fn work_for_window(hwnd: HWND) -> RECT {
    if hwnd.is_null() {
        // Ownerless dialogs open on the primary monitor.
        return work_for_rect(bounds(0, 0, SIZE { cx: 1, cy: 1 }));
    }
    work_area(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))
}

unsafe fn work_for_rect(rect: RECT) -> RECT {
    work_area(MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST))
}

pub fn fit(x: i32, y: i32, desired: SIZE, work: RECT) -> RECT {
    let available = size(work);
    let width = desired.cx.clamp(1, available.cx);
    let height = desired.cy.clamp(1, available.cy);
    let left = x.clamp(work.left, work.right - width);
    let top = y.clamp(work.top, work.bottom - height);
    bounds(left, top, SIZE { cx: width, cy: height })
}

pub unsafe fn restored(x: i32, y: i32, desired: SIZE) -> RECT {
    let work = work_for_rect(bounds(x, y, desired));
    fit(x, y, desired, work)
}

pub unsafe fn centered(owner: HWND, desired: SIZE) -> RECT {
    let work = work_for_window(owner);
    let anchor = if owner.is_null() || IsIconic(owner) != 0 { work } else { window_rect(owner) };
    let area = size(anchor);
    fit(anchor.left + (area.cx - desired.cx) / 2,
        anchor.top + (area.cy - desired.cy) / 2, desired, work)
}

pub unsafe fn outer_size(client: SIZE, style: u32, dpi: u32, work: RECT) -> SIZE {
    let dpi = if dpi == 0 { GetDpiForSystem() } else { dpi };
    let mut rect = bounds(0, 0, client);
    // Scrollbars consume client space only when the requested content cannot fit.
    let style = style & !(WS_HSCROLL | WS_VSCROLL);
    if AdjustWindowRectExForDpi(&mut rect, style, 0, 0, dpi) == 0 {
        AdjustWindowRect(&mut rect, style, 0);
    }
    // If only one axis overflows, leave room for its scrollbar on the other
    // axis instead of introducing an unnecessary second scrollbar.
    let mut outer = size(rect);
    let available = size(work);
    let bars = super::viewport::bar_size(dpi);
    if outer.cy > available.cy { outer.cx += bars.cx; }
    if outer.cx > available.cx { outer.cy += bars.cy; }
    outer
}

pub unsafe fn normal(hwnd: HWND) -> bool {
    IsIconic(hwnd) == 0 && IsZoomed(hwnd) == 0
}

pub unsafe fn refit(hwnd: HWND, fixed: Option<SIZE>) {
    if !normal(hwnd) { return; }
    let rect = window_rect(hwnd);
    fit_window(hwnd, fixed, rect, work_for_window(hwnd), GetDpiForWindow(hwnd));
}

pub fn is_change(msg: u32, wp: WPARAM) -> bool {
    matches!(msg, WM_DPICHANGED | WM_DISPLAYCHANGE)
        || (msg == WM_SETTINGCHANGE && wp == SPI_SETWORKAREA)
}

pub unsafe fn handle_change(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, fixed: Option<SIZE>) -> bool {
    let dpi_changed = msg == WM_DPICHANGED;
    if !normal(hwnd) { return false; }
    if dpi_changed {
        let suggested = *(lp as *const RECT);
        fit_window(hwnd, fixed, suggested, work_for_rect(suggested), wp as u16 as u32);
    } else {
        refit(hwnd, fixed);
    }
    dpi_changed
}

unsafe fn fit_window(hwnd: HWND, fixed: Option<SIZE>, anchor: RECT, work: RECT, dpi: u32) {
    let desired = if let Some(client) = fixed {
        super::viewport::reset(hwnd);
        outer_size(client, GetWindowLongW(hwnd, GWL_STYLE) as u32, dpi, work)
    } else {
        // Windows enforces the tracking minimum in SetWindowPos. Account for
        // that growth before choosing the origin, including new scrollbar space.
        let mut info: MINMAXINFO = std::mem::zeroed();
        SendMessageW(hwnd, WM_GETMINMAXINFO, 0, &mut info as *mut _ as LPARAM);
        let min = info.ptMinTrackSize;
        let size = size(anchor);
        SIZE { cx: size.cx.max(min.x), cy: size.cy.max(min.y) }
    };
    let rect = fit(anchor.left, anchor.top, desired, work);
    let old = window_rect(hwnd);
    if rect.left != old.left || rect.top != old.top || rect.right != old.right || rect.bottom != old.bottom {
        let extent = size(rect);
        SetWindowPos(hwnd, null_mut(), rect.left, rect.top, extent.cx, extent.cy,
                     SWP_NOZORDER | SWP_NOACTIVATE);
    }
    if let Some(client) = fixed {
        super::viewport::layout_rect(hwnd, client);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_preserves_valid_negative_positions_and_respects_taskbars() {
        let work = RECT { left: -1920, top: -1040, right: -48, bottom: 0 };
        let requested = SIZE { cx: 800, cy: 600 };
        let r = fit(-1500, -800, requested, work);
        assert_eq!((r.left, r.top, r.right, r.bottom), (-1500, -800, -700, -200));
        let r = fit(1200, 700, requested, work);
        assert_eq!((r.left, r.top, r.right, r.bottom), (-848, -600, -48, 0));
        let r = fit(-3000, -2000, SIZE { cx: 1722, cy: 1156 }, work);
        assert_eq!((r.left, r.top, r.right, r.bottom), (-1920, -1040, -198, 0));
    }
}
