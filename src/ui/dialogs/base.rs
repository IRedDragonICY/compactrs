#![allow(unsafe_op_in_unsafe_fn)]
use crate::types::*;
use crate::ui::framework::{WindowHandler, WindowBuilder, WindowAlignment, show_modal};

pub fn scaled_size(width: i32, height: i32) -> SIZE {
    SIZE { cx: crate::ui::theme::scale(width), cy: crate::ui::theme::scale(height) }
}

/// Shows a fixed-size modal dialog or brings its existing window to the front.
/// Returns true if the modal loop ran (window closed), false if an existing window was brought to front.
pub unsafe fn show_modal_singleton<T: WindowHandler>(
    parent: HWND, 
    state: &mut T, 
    class_name: &str, 
    title: &str, 
    is_dark: bool
) -> bool {
    let class_name_w = crate::utils::to_wstring(class_name);
    let existing_hwnd = FindWindowW(class_name_w.as_ptr(), std::ptr::null());
    
    if existing_hwnd != std::ptr::null_mut() {
        ShowWindow(existing_hwnd, SW_RESTORE);
        SetForegroundWindow(existing_hwnd);
        return false;
    }
    
    let bg_brush = crate::ui::theme::get_background_brush(is_dark);
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
    show_modal(
        WindowBuilder::new(state, class_name, title)
            .style(style)
            .align(WindowAlignment::CenterOnParent)
            .background(bg_brush),
        parent
    );
    true
}
