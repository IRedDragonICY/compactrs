//! Keep the layout's minimum content size when a monitor cannot fit it.
#![allow(unsafe_op_in_unsafe_fn)]

use super::{placement, theme};
use crate::types::*;
use crate::utils::get_client_rect;
use std::ptr::null;

const SB_HORZ: i32 = 0;
const SB_VERT: i32 = 1;
const WM_VSCROLL: u32 = 0x0115;
const WM_MOUSEWHEEL: u32 = 0x020a;
const SIF_RANGE: u32 = 1;
const SIF_PAGE: u32 = 2;
const SIF_POS: u32 = 4;
const SIF_TRACKPOS: u32 = 16;
const UPDATING: &[u16] = crate::w!("CompactRS_UpdatingScrollbars");

#[repr(C)]
#[derive(Default)]
struct ScrollInfo {
    size: u32,
    mask: u32,
    min: i32,
    max: i32,
    page: u32,
    pos: i32,
    track: i32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetScrollInfo(hwnd: HWND, bar: i32, info: *mut ScrollInfo) -> BOOL;
    fn SetScrollInfo(hwnd: HWND, bar: i32, info: *const ScrollInfo, redraw: BOOL) -> i32;
    fn ScrollWindow(hwnd: HWND, dx: i32, dy: i32, area: *const RECT, clip: *const RECT) -> BOOL;
    pub fn GetFocus() -> HWND;
}

unsafe fn scroll_info(hwnd: HWND, bar: i32) -> ScrollInfo {
    let mut info = ScrollInfo {
        size: std::mem::size_of::<ScrollInfo>() as u32,
        mask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_TRACKPOS,
        ..Default::default()
    };
    GetScrollInfo(hwnd, bar, &mut info);
    info
}

unsafe fn scroll(hwnd: HWND, bar: i32, mut info: ScrollInfo, pos: i32) {
    let old = info.pos;
    info.mask = SIF_POS;
    info.pos = pos;
    let delta = old - SetScrollInfo(hwnd, bar, &info, TRUE);
    if delta != 0 {
        let (dx, dy) = if bar == SB_HORZ { (delta, 0) } else { (0, delta) };
        // A null area moves all child windows, including fully off-screen controls.
        ScrollWindow(hwnd, dx, dy, null(), null());
        InvalidateRect(hwnd, null(), TRUE);
    }
}

/// Include both bars when adding one leaves too little room on the other axis.
fn page_size(available: SIZE, content: SIZE, bars: SIZE) -> SIZE {
    let mut page = available;
    if content.cy > page.cy { page.cx -= bars.cx; }
    if content.cx > page.cx { page.cy -= bars.cy; }
    if content.cy > page.cy { page.cx = available.cx - bars.cx; }
    page
}

pub unsafe fn bar_size(dpi: u32) -> SIZE {
    SIZE {
        cx: GetSystemMetricsForDpi(2, dpi), // SM_CXVSCROLL
        cy: GetSystemMetricsForDpi(3, dpi), // SM_CYHSCROLL
    }
}

pub unsafe fn layout_rect(hwnd: HWND, minimum: SIZE) -> RECT {
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let client = get_client_rect(hwnd);
    let mut available = placement::size(client);
    if style & (WS_VSCROLL | WS_HSCROLL) == 0 &&
        available.cx >= minimum.cx && available.cy >= minimum.cy {
        return client;
    }
    let bars = bar_size(GetDpiForWindow(hwnd));
    if style & WS_VSCROLL != 0 { available.cx += bars.cx; }
    if style & WS_HSCROLL != 0 { available.cy += bars.cy; }
    let page = page_size(available, minimum, bars);
    // SetScrollInfo can synchronously send WM_SIZE while changing the frame.
    SetPropW(hwnd, UPDATING.as_ptr(), hwnd);
    let update = |bar, extent: i32, visible: i32| {
        let mut info = scroll_info(hwnd, bar);
        info.mask = SIF_RANGE | SIF_PAGE | SIF_POS;
        info.max = extent - 1;
        info.page = visible.max(1) as u32;
        SetScrollInfo(hwnd, bar, &info, TRUE)
    };
    let x = update(SB_HORZ, minimum.cx, page.cx);
    let y = update(SB_VERT, minimum.cy, page.cy);
    RemovePropW(hwnd, UPDATING.as_ptr());
    let client = get_client_rect(hwnd);
    RECT { left: -x, top: -y, right: client.right.max(minimum.cx) - x,
           bottom: client.bottom.max(minimum.cy) - y }
}

pub unsafe fn handle_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
    if msg == WM_SIZE { return !GetPropW(hwnd, UPDATING.as_ptr()).is_null(); }
    let bar = match msg {
        WM_HSCROLL if lp == 0 => SB_HORZ,
        WM_VSCROLL if lp == 0 => SB_VERT,
        WM_MOUSEWHEEL if wp & 4 != 0 => SB_HORZ, // Shift
        WM_MOUSEWHEEL => SB_VERT,
        _ => return false,
    };
    let flag = if bar == SB_HORZ { WS_HSCROLL } else { WS_VSCROLL };
    if GetWindowLongW(hwnd, GWL_STYLE) as u32 & flag == 0 { return false; }
    let info = scroll_info(hwnd, bar);
    let line = theme::scale(24);
    let pos = if msg == WM_MOUSEWHEEL {
        info.pos - (wp >> 16) as i16 as i32 * 3 * line / 120
    } else {
        match wp as u16 {
            0 => info.pos - line,
            1 => info.pos + line,
            2 => info.pos - info.page as i32,
            3 => info.pos + info.page as i32,
            4 | 5 => info.track,
            6 => 0,
            7 => info.max,
            _ => return true,
        }
    };
    scroll(hwnd, bar, info, pos);
    true
}

pub unsafe fn reset(hwnd: HWND) {
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    for (bar, flag) in [(SB_HORZ, WS_HSCROLL), (SB_VERT, WS_VSCROLL)] {
        if style & flag != 0 { scroll(hwnd, bar, scroll_info(hwnd, bar), 0); }
    }
}

pub unsafe fn reveal(hwnd: HWND, child: HWND) {
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    if child.is_null() || child == hwnd || style & (WS_HSCROLL | WS_VSCROLL) == 0 { return; }
    let mut rect = placement::window_rect(child);
    MapWindowPoints(std::ptr::null_mut(), hwnd, &mut rect as *mut _ as *mut POINT, 2);
    let client = get_client_rect(hwnd);
    for (bar, flag, start, end, page) in [
        (SB_HORZ, WS_HSCROLL, rect.left, rect.right, client.right),
        (SB_VERT, WS_VSCROLL, rect.top, rect.bottom, client.bottom),
    ] {
        if style & flag == 0 { continue; }
        let delta = if start < 0 { start } else { (end - page).max(0) };
        if delta != 0 {
            let info = scroll_info(hwnd, bar);
            let pos = info.pos + delta;
            scroll(hwnd, bar, info, pos);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_moves_offscreen_children_and_reveals_keyboard_targets() {
        use std::ptr::null_mut;
        unsafe {
            let create = |parent, style, x, y, side| CreateWindowExW(
                0, crate::w!("STATIC").as_ptr(), null(), style, x, y, side, side,
                parent, null_mut(), GetModuleHandleW(null()), null_mut(),
            );
            let hwnd = create(null_mut(), WS_OVERLAPPEDWINDOW, 0, 0, 400);
            assert!(!hwnd.is_null());
            let child = create(hwnd, WS_CHILD | WS_VISIBLE, 760, 680, 40);
            assert!(!child.is_null());
            let original = placement::window_rect(child);
            layout_rect(hwnd, SIZE { cx: 800, cy: 720 });
            let page = get_client_rect(hwnd);
            reveal(hwnd, child);
            let moved = placement::window_rect(child);
            assert_eq!(original.left - moved.left, 800 - page.right);
            assert_eq!(original.top - moved.top, 720 - page.bottom);

            reset(hwnd);
            let restored = placement::window_rect(child);
            assert_eq!((restored.left, restored.top), (original.left, original.top));
            layout_rect(hwnd, SIZE { cx: 100, cy: 100 });
            assert_eq!(GetWindowLongW(hwnd, GWL_STYLE) as u32 & (WS_HSCROLL | WS_VSCROLL), 0);
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn either_scrollbar_can_require_the_other() {
        let available = SIZE { cx: 900, cy: 700 };
        let bars = SIZE { cx: 26, cy: 26 };
        for content in [SIZE { cx: 890, cy: 750 }, SIZE { cx: 950, cy: 690 }] {
            let page = page_size(available, content, bars);
            assert_eq!((page.cx, page.cy), (874, 674));
        }
    }
}
