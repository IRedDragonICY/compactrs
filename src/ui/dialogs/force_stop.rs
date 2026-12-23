#![allow(unsafe_op_in_unsafe_fn)]
use crate::ui::builder::ControlBuilder;
use crate::ui::theme;
use crate::ui::{placement, viewport};
use crate::ui::framework::get_window_state;
use crate::utils::to_wstring;
use crate::w;
use crate::types::*;

const TIMER_ID: usize = 1;
const IDC_BTN_YES: u16 = 3001;
const IDC_BTN_NO: u16 = 3002;
const IDC_LBL_MSG: u16 = 3003;

struct DialogState {
    process_name: String,
    seconds_left: u32,
    result: bool,
    is_dark: bool,
}

pub unsafe fn show_force_stop_dialog(parent: HWND, process_name: &str, is_dark: bool) -> bool { unsafe {
    let instance = GetModuleHandleW(std::ptr::null_mut());
    let cls = w!("CompactRS_ForceStopDialog");
    let title = w!("File Locked");
    
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(dialog_wnd_proc),
        hInstance: instance,
        hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
        lpszClassName: cls.as_ptr(),
        hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
        cbClsExtra: 0,
        cbWndExtra: 0,
        hIcon: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null_mut(),
    };
    RegisterClassW(&wc);

    let style = WS_POPUP | WS_VISIBLE | WS_CAPTION | WS_SYSMENU;
    let outer = placement::outer_size(client_size(), style, GetDpiForWindow(parent),
                                      placement::work_for_window(parent));
    let rect = placement::centered(parent, outer);
    let size = placement::size(rect);

    let mut state = DialogState {
        process_name: process_name.to_string(),
        seconds_left: 5,
        result: false, 
        is_dark,
    };

    let _hwnd = CreateWindowExW(
        0,
        cls.as_ptr(),
        title.as_ptr(),
        style,
        rect.left, rect.top, size.cx, size.cy,
        parent,
        std::ptr::null_mut(),
        instance,
        &mut state as *mut _ as *mut _,
    );

    EnableWindow(parent, 0);
    
    crate::ui::framework::run_message_loop(_hwnd);
    
    EnableWindow(parent, 1);
    
    state.result
}}

fn client_size() -> SIZE {
    super::base::scaled_size(380, 142) // 20 units below the buttons
}

unsafe extern "system" fn dialog_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT { unsafe {
    if viewport::handle_message(hwnd, msg, wparam, lparam) { return 0; }
    if placement::is_change(msg, wparam)
        && placement::handle_change(hwnd, msg, wparam, lparam, Some(client_size())) {
        return 0;
    }
    let get_state = || get_window_state::<DialogState>(hwnd);

    if let Some(st) = get_state() {
        if let Some(result) = theme::handle_standard_colors(hwnd, msg, wparam, st.is_dark) {
            return result;
        }
    }

    match msg {
        WM_CREATE => {
            let createstruct = &*(lparam as *const CREATESTRUCTW);
            let state_ptr = createstruct.lpCreateParams as *mut DialogState;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            viewport::layout_rect(hwnd, client_size());
            
            let instance = GetModuleHandleW(std::ptr::null_mut());
            
            if let Some(st) = state_ptr.as_ref() {
                let is_dark = st.is_dark;
                
                crate::ui::theme::set_window_frame_theme(hwnd, is_dark);
            
                let proc_w = to_wstring(&st.process_name);
                let msg_wide = crate::utils::concat_wstrings(&[
                    w!("Process '"),
                    &proc_w,
                    w!("' is locking this file.\nForce Stop and try again?")
                ]);

                let static_cls = w!("STATIC");
                
                let _h_msg = CreateWindowExW(
                    0,
                    static_cls.as_ptr(),
                    msg_wide.as_ptr(),
                    WS_VISIBLE | WS_CHILD,
                    crate::ui::theme::scale(20), crate::ui::theme::scale(20), crate::ui::theme::scale(340), crate::ui::theme::scale(60),
                    hwnd,
                    IDC_LBL_MSG as isize as HMENU,
                    instance,
                    std::ptr::null_mut()
                );
                
                ControlBuilder::new(hwnd, IDC_BTN_YES)
                    .text_w(w!("Force Stop (Yes)")).pos(40, 90).size(130, 32).dark_mode(is_dark).build();
                
                let sec_w = crate::utils::u64_to_wstring(st.seconds_left as u64);
                let no_wide = crate::utils::concat_wstrings(&[w!("Cancel ("), &sec_w, w!(")")]);
                
                ControlBuilder::new(hwnd, IDC_BTN_NO)
                    .text_w(&no_wide).pos(190, 90).size(130, 32).dark_mode(is_dark).build();
                
                SetTimer(hwnd, TIMER_ID, 1000, None);
            }
            0
        },
        
        WM_TIMER => {
            if wparam == TIMER_ID {
                if let Some(st) = get_state() {
                    if st.seconds_left > 0 {
                        st.seconds_left -= 1;
                        
                        let sec_w = crate::utils::u64_to_wstring(st.seconds_left as u64);
                        let no_wide = crate::utils::concat_wstrings(&[w!("Cancel ("), &sec_w, w!(")")]);
                        
                        let h_btn = GetDlgItem(hwnd, IDC_BTN_NO as i32);
                        if h_btn != std::ptr::null_mut() {
                             SetWindowTextW(h_btn, no_wide.as_ptr());
                        }

                        if st.seconds_left == 0 {
                            st.result = false;
                            DestroyWindow(hwnd);
                        }
                    }
                }
            }
            0
        },
        
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as u16;
            match id {
                IDC_BTN_YES => {
                    if let Some(st) = get_state() {
                        st.result = true;
                    }
                    DestroyWindow(hwnd);
                },
                IDC_BTN_NO => {
                    if let Some(st) = get_state() {
                        st.result = false;
                    }
                    DestroyWindow(hwnd);
                },
                _ => {}
            }
            0
        },
        
        WM_CLOSE => {
             if let Some(st) = get_state() {
                st.result = false;
            }
            DestroyWindow(hwnd);
            0
        }

        WM_DESTROY => {
            KillTimer(hwnd, TIMER_ID);
            PostQuitMessage(0);
            0
        },
        
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}}
