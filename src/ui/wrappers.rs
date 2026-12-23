#![allow(dead_code)]
use std::cell::Cell;
use crate::types::*;
use crate::ui::theme::{scale, ui_scale};
use crate::utils::to_wstring;


/// Safe wrapper for Button controls (including Checkboxes and RadioButtons)
#[derive(Clone, Copy)]
pub struct Button { hwnd: HWND }
impl Button {
    pub fn new(hwnd: HWND) -> Self { Self { hwnd } }
    
    pub fn is_checked(&self) -> bool { 
        unsafe { SendMessageW(self.hwnd, BM_GETCHECK, 0, 0) == 1 } 
    }
    
    pub fn set_checked(&self, checked: bool) { 
        unsafe { SendMessageW(self.hwnd, BM_SETCHECK, if checked { 1 } else { 0 }, 0); } 
    }
    
    pub fn set_enabled(&self, enabled: bool) { 
        unsafe { EnableWindow(self.hwnd, if enabled { 1 } else { 0 }); } 
    }
    
    pub fn set_text(&self, text: &str) { 
        let w = to_wstring(text);
        unsafe { SetWindowTextW(self.hwnd, w.as_ptr()); }
    }

    pub fn set_text_w(&self, text: &[u16]) {
        unsafe { SetWindowTextW(self.hwnd, text.as_ptr()); }
    }
}

/// Safe wrapper for ComboBox controls
#[derive(Clone, Copy)]
pub struct ComboBox { hwnd: HWND }
impl ComboBox {
    pub fn new(hwnd: HWND) -> Self { Self { hwnd } }
    
    pub fn get_selected_index(&self) -> i32 { 
        unsafe { SendMessageW(self.hwnd, CB_GETCURSEL, 0, 0) as i32 } 
    }
    
    pub fn set_selected_index(&self, index: i32) { 
        unsafe { SendMessageW(self.hwnd, CB_SETCURSEL, index as usize, 0); } 
    }
    
    pub fn add_string(&self, text: &str) {
        let w = to_wstring(text);
        unsafe { SendMessageW(self.hwnd, CB_ADDSTRING, 0, w.as_ptr() as isize); }
    }
    
    pub fn clear(&self) { 
        unsafe { SendMessageW(self.hwnd, CB_RESETCONTENT, 0, 0); } 
    }
    
    pub fn set_enabled(&self, enabled: bool) { 
        unsafe { EnableWindow(self.hwnd, if enabled { 1 } else { 0 }); } 
    }
}

/// Safe wrapper for Static/Label controls
#[derive(Clone, Copy)]
pub struct Label { hwnd: HWND }
impl Label {
    pub fn new(hwnd: HWND) -> Self { Self { hwnd } }
    
    pub fn set_text(&self, text: &str) {
        let w = to_wstring(text);
        unsafe { SetWindowTextW(self.hwnd, w.as_ptr()); }
    }
    
    pub fn set_text_w(&self, text: &[u16]) {
        unsafe { SetWindowTextW(self.hwnd, text.as_ptr()); }
    }
}

/// Safe wrapper for ProgressBar controls
#[derive(Clone, Copy)]
pub struct ProgressBar { hwnd: HWND }
impl ProgressBar {
    pub fn new(hwnd: HWND) -> Self { Self { hwnd } }
    
    pub fn set_range(&self, min: i32, max: i32) { 
        unsafe { SendMessageW(self.hwnd, PBM_SETRANGE32, min as usize, max as isize); } 
    }
    
    pub fn set_pos(&self, pos: i32) { 
        unsafe { SendMessageW(self.hwnd, PBM_SETPOS, pos as usize, 0); } 
    }
}

/// Safe wrapper for Trackbar (Slider) controls
#[derive(Clone, Copy)]
pub struct Trackbar { hwnd: HWND }
impl Trackbar {
    pub fn new(hwnd: HWND) -> Self { Self { hwnd } }
    
    pub fn set_range(&self, min: u32, max: u32) {
        // TBM_SETRANGE: WPARAM=Redraw(TRUE), LPARAM=LOWORD(Min)|HIWORD(Max)
        let lparam = (min & 0xFFFF) | ((max << 16) & 0xFFFF0000);
        unsafe { SendMessageW(self.hwnd, TBM_SETRANGE, 1, lparam as isize); }
    }
    
    pub fn set_pos(&self, pos: u32) {
        unsafe { SendMessageW(self.hwnd, TBM_SETPOS, 1, pos as isize); }
    }
    
    pub fn get_pos(&self) -> u32 {
        unsafe { SendMessageW(self.hwnd, TBM_GETPOS, 0, 0) as u32 }
    }
}
// Helper to get text from a window
pub fn get_window_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len > 0 {
            let mut buf = vec![0u16; (len + 1) as usize];
            let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), len + 1);
            if copied > 0 {
                return String::from_utf16_lossy(&buf[..copied as usize]);
            }
        }
        String::new()
    }

}
pub(crate) const WM_REFRESH_COLUMNS: u32 = 0x8000 + 12;

/// Resizable columns with a leading Path column that fills unused space until dragged.
#[derive(Default)]
pub(crate) struct ListColumns {
    widths: Vec<Cell<f32>>,
    last_scale: Cell<f32>,
    auto_path: Cell<Option<i32>>,
}

impl ListColumns {
    pub(crate) unsafe fn on_header_notify(parent: HWND, code: u32) {
        const HDN_ENDTRACKW: u32 = HDN_FIRST - 27;
        const HDN_ENDTRACKA: u32 = HDN_FIRST - 7;
        if matches!(code, HDN_ENDTRACKW | HDN_ENDTRACKA | HDN_DIVIDERDBLCLICKW | HDN_DIVIDERDBLCLICKA) {
            // The list commits the final width after the header notification returns.
            unsafe { PostMessageW(parent, WM_REFRESH_COLUMNS, 0, 0); }
        }
    }

    pub fn new(list: ListView, columns: &[(&str, i32)]) -> Self {
        for (i, &(title, width)) in columns.iter().enumerate() {
            list.add_column(i as i32, title, scale(width));
        }
        Self {
            widths: columns.iter().map(|&(_, w)| Cell::new(w as f32)).collect(),
            last_scale: Cell::new(ui_scale()),
            auto_path: Cell::new(Some(scale(columns[0].1))),
        }
    }

    pub fn update(&self, list: ListView) {
        let current = ui_scale();
        let previous = self.last_scale.replace(current);
        let mut occupied = 0;
        for (i, logical) in self.widths.iter().enumerate() {
            let actual = list.column_width(i);
            if i == 0 && self.auto_path.get() == Some(actual) {
                continue;
            }
            if i == 0 {
                self.auto_path.set(None);
            }

            // Remember a drag in logical units. Don't accumulate pixel rounding on scale changes.
            if actual != (logical.get() * previous).round() as i32 {
                logical.set(actual as f32 / previous);
            }
            let width = (logical.get() * current).round() as i32;
            if width != actual {
                list.set_column_width(i as i32, width);
            }
            occupied += width;
        }
        // Removing the horizontal scrollbar can also free enough room to
        // remove the vertical one. Recheck the resulting client width once.
        for _ in 0..2 {
            let Some(last) = self.auto_path.get() else { break };
            let client = crate::utils::get_client_rect(list.hwnd);
            let width = (client.right - client.left - occupied).max(scale(100));
            if width == last { break; }
            self.auto_path.set(Some(width));
            list.set_column_width(0, width);
        }
    }
}

/// Safe wrapper for ListView controls
#[derive(Clone, Copy)]
pub struct ListView { hwnd: HWND }
impl ListView {
    pub fn new(hwnd: HWND) -> Self { Self { hwnd } }
    
    /// Clear all columns from the ListView
    pub fn clear_columns(&self) {
        const LVM_DELETECOLUMN: u32 = 0x101C;
        // Delete columns from the end to avoid index shifting issues
        loop {
            let result = unsafe { SendMessageW(self.hwnd, LVM_DELETECOLUMN, 0, 0) };
            if result == 0 { break; } // No more columns
        }
    }
    
    pub fn add_column(&self, index: i32, text: &str, width: i32) {
        let w_text = to_wstring(text);
        let mut col = unsafe { std::mem::zeroed::<LVCOLUMNW>() };
        col.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_SUBITEM | LVCF_FMT;
        col.fmt = LVCFMT_LEFT as i32;
        col.cx = width;
        col.pszText = w_text.as_ptr() as *mut _;
        col.iSubItem = index;
        
        unsafe { SendMessageW(self.hwnd, LVM_INSERTCOLUMNW, index as usize, &col as *const _ as isize); }
    }
    
    pub fn column_width(&self, index: usize) -> i32 {
        unsafe { SendMessageW(self.hwnd, LVM_GETCOLUMNWIDTH, index, 0) as i32 }
    }

    /// Set column width. Use width = -2 for LVSCW_AUTOSIZE_USEHEADER (fill remaining space)
    pub fn set_column_width(&self, index: i32, width: i32) {
        const LVM_SETCOLUMNWIDTH: u32 = 0x101E;
        unsafe { SendMessageW(self.hwnd, LVM_SETCOLUMNWIDTH, index as usize, width as isize); }
    }
    
    pub fn insert_item(&self, index: i32, text: &str, image_index: i32) {
        let w_text = to_wstring(text);
        let mut item = unsafe { std::mem::zeroed::<LVITEMW>() };
        item.mask = LVIF_TEXT | LVIF_IMAGE;
        item.iItem = index;
        item.iSubItem = 0;
        item.pszText = w_text.as_ptr() as *mut _;
        item.iImage = image_index;
        
        unsafe { SendMessageW(self.hwnd, LVM_INSERTITEMW, 0, &item as *const _ as isize); }
    }
    
    pub fn set_item_text(&self, index: i32, sub_index: i32, text: &str) {
        let w_text = to_wstring(text);
        let mut item = unsafe { std::mem::zeroed::<LVITEMW>() };
        item.mask = LVIF_TEXT;
        item.iItem = index;
        item.iSubItem = sub_index;
        item.pszText = w_text.as_ptr() as *mut _;
        
        
        unsafe { SendMessageW(self.hwnd, LVM_SETITEMW, 0, &item as *const _ as isize); }
    }

    pub fn set_item_text_w(&self, index: i32, sub_index: i32, text: &[u16]) {
        let mut item = unsafe { std::mem::zeroed::<LVITEMW>() };
        item.mask = LVIF_TEXT;
        item.iItem = index;
        item.iSubItem = sub_index;
        item.pszText = text.as_ptr() as *mut _;
        
        unsafe { SendMessageW(self.hwnd, LVM_SETITEMW, 0, &item as *const _ as isize); }
    }
    
    pub fn clear(&self) {
        unsafe { SendMessageW(self.hwnd, LVM_DELETEALLITEMS, 0, 0); }
    }

    pub fn get_selection_mark(&self) -> i32 {
         unsafe { SendMessageW(self.hwnd, LVM_GETSELECTIONMARK, 0, 0) as i32 }
    }

    pub fn set_extended_style(&self, style: u32) {
        unsafe {
            SendMessageW(self.hwnd, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, style as isize);
        }
    }

    pub fn apply_theme(&self, is_dark: bool) {
        // Use centralized flat theme helper (no borders, no grid lines)
        unsafe { crate::ui::theme::apply_flat_listview_theme(self.hwnd, is_dark); }
    }

    /// Installs a subclass to handle custom drawing for the header in dark mode.
    /// This is required because standard themes often fail to set white text for headers.
    pub fn fix_header_dark_mode(&self, parent_check_hwnd: HWND) {
        unsafe {
            let _ = SetWindowSubclass(
                self.hwnd,
                Some(header_subclass_proc),
                4242, // Subclass ID
                parent_check_hwnd as usize,
            );
        }
    }
}

/// Subclass procedure for flat header drawing.
unsafe extern "system" fn header_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uidsubclass: usize,
    dwrefdata: usize,
) -> LRESULT {
    unsafe {
        if umsg == WM_NOTIFY {
            let nmhdr = &*(lparam as *const NMHDR);
            ListColumns::on_header_notify(dwrefdata as HWND, nmhdr.code);
            
            if nmhdr.code == NM_CUSTOMDRAW {
                let h_header = SendMessageW(hwnd, LVM_GETHEADER, 0, 0) as HWND;
                
                // Handle header custom draw for flat look
                if nmhdr.hwndFrom == h_header {
                    let nmcd = &mut *(lparam as *mut NMCUSTOMDRAW);
                    let is_dark = crate::ui::theme::is_system_dark_mode();
                    
                    if let Some(result) = crate::ui::theme::handle_flat_header_customdraw(h_header, nmcd, is_dark) {
                        return result;
                    }
                }
            }
        }
        DefSubclassProc(hwnd, umsg, wparam, lparam)
    }
}
