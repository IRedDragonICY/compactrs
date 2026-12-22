//! FileListView - A Facade for Win32 ListView control.
//!
//! Encapsulates raw Win32 API calls (`SendMessageW`, `LVM_*`) behind a clean,
//! high-level Rust interface. All unsafe Win32 operations are contained within
//! this module.

use crate::types::*;
use crate::ui::theme::scale;
use crate::ui::wrappers::{ListColumns, ListView};

use super::base::Component;
use crate::ui::state::{BatchItem, BatchStatus, ProcessingState};
use crate::w;

/// Define columns: (Name, Width)
const COLUMN_DEFS: &[(&str, i32)] = &[
    ("Path", 250),
    ("Current", 70),
    ("Algorithm", 70),
    ("Action", 70),
    ("Size", 75),
    ("Est. Size", 75),
    ("On Disk", 75),
    ("Ratio", 60),
    ("Progress", 70),
    ("Status", 80),
    ("▶ Start", 110),
];

/// Column indices for the FileListView
pub mod columns {
    pub const PATH: i32 = 0;
    pub const CURRENT: i32 = 1;
    pub const ALGORITHM: i32 = 2;
    pub const ACTION: i32 = 3;
    pub const SIZE: i32 = 4;
    pub const EST_SIZE: i32 = 5;
    pub const ON_DISK: i32 = 6;
    pub const RATIO: i32 = 7;
    pub const PROGRESS: i32 = 8;
    pub const STATUS: i32 = 9;
    pub const START: i32 = 10;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowAction {
    Watch,
    Start,
    Pause,
    Resume,
    Stop,
}

impl RowAction {
    fn icon(self) -> char {
        match self {
            Self::Watch => '👁',
            Self::Start | Self::Resume => '▶',
            Self::Pause => '⏸',
            Self::Stop => '⏹',
        }
    }
}

// Drawing and hit testing must use the same slots, even after a column drag.
pub(crate) fn row_actions(
    cell: RECT,
    state: ProcessingState,
    status: &BatchStatus,
) -> impl Iterator<Item = (RowAction, RECT)> {
    use RowAction::*;
    let actions: &[RowAction] = match (state, status) {
        (ProcessingState::Idle | ProcessingState::Stopped, _) => &[Watch, Start],
        (ProcessingState::Running, BatchStatus::Processing) => &[Watch, Pause, Stop],
        (ProcessingState::Paused, BatchStatus::Processing | BatchStatus::Pending) => &[Watch, Resume, Stop],
        _ => &[Watch],
    };
    let width = scale(32).min((cell.right - cell.left) / actions.len() as i32);
    actions.iter().copied().enumerate().map(move |(i, action)| {
        let left = cell.left + i as i32 * width;
        (action, RECT { left, right: left + width, ..cell })
    })
}

/// A high-level facade for the Win32 Virtual ListView control used to display batch items.
pub struct FileListView {
    hwnd: HWND,
    columns: ListColumns,
    /// Handle to the "empty state" label overlay shown when no items are present.
    hwnd_empty_label: HWND,
}

impl FileListView {
    /// Creates a new FileListView control.
    pub unsafe fn new(parent: HWND, x: i32, y: i32, w: i32, h: i32, id: u16) -> Self { unsafe {
        let instance = GetModuleHandleW(std::ptr::null_mut());

        let class_name = w!("SysListView32");
        let empty_str = w!("");

        // Added LVS_OWNERDATA for Virtual List View
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            empty_str.as_ptr(),
            WS_VISIBLE | WS_CHILD | LVS_REPORT | LVS_SHOWSELALWAYS | LVS_OWNERDATA,
            x,
            y,
            w,
            h,
            parent,
            id as usize as HMENU,
            instance,
            std::ptr::null_mut(),
        );

        SendMessageW(
            hwnd,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize,
        );

        let static_class = w!("Static");
        let empty_label_text = w!("Drop files here or click 'Add Folder' to start");
        let hwnd_empty_label = CreateWindowExW(
            0,
            static_class.as_ptr(),
            empty_label_text.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_CENTER,
            0, 0, 300, 20,
            parent,
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );

        if hwnd_empty_label != std::ptr::null_mut() {
            let font = crate::ui::theme::get_app_font();
            SendMessageW(hwnd_empty_label, WM_SETFONT, font as usize, 1);
        }

        Self {
            hwnd,
            hwnd_empty_label,
            columns: ListColumns::new(ListView::new(hwnd), COLUMN_DEFS),
        }
    }}

    #[inline]
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn set_item_count(&self, count: i32) {
        unsafe {
            SendMessageW(self.hwnd, LVM_SETITEMCOUNT, count as usize, LVSICF_NOINVALIDATEALL as isize);
            self.update_columns();
            InvalidateRect(self.hwnd, std::ptr::null_mut(), 1);
            self.update_empty_state();
        }
    }

    pub fn redraw_item(&self, row: i32) {
        unsafe {
            SendMessageW(self.hwnd, LVM_REDRAWITEMS, row as usize, row as isize);
            UpdateWindow(self.hwnd);
        }
    }

    pub fn redraw_all(&self) {
        let count = self.get_item_count();
        if count > 0 {
            unsafe {
                SendMessageW(self.hwnd, LVM_REDRAWITEMS, 0, (count - 1) as isize);
                UpdateWindow(self.hwnd);
            }
        }
    }

    pub fn get_selected_indices(&self) -> Vec<usize> {
        let mut selected = Vec::new();
        let mut item_idx: i32 = -1;

        unsafe {
            loop {
                let start_param = if item_idx < 0 { -1isize as usize } else { item_idx as usize };
                let next = SendMessageW(
                    self.hwnd,
                    LVM_GETNEXTITEM,
                    start_param,
                    LVNI_SELECTED as isize,
                );
                if (next as i32) < 0 {
                    break;
                }
                item_idx = next as i32;
                selected.push(item_idx as usize);
            }
        }

        selected
    }

    pub fn set_theme(&self, is_dark: bool) {
        unsafe {
            crate::ui::theme::apply_flat_listview_theme(self.hwnd, is_dark);
            let _ = InvalidateRect(self.hwnd, std::ptr::null_mut(), 1);
        }
    }

    pub fn apply_subclass(&self, main_hwnd: HWND) {
        unsafe {
            let _ = SetWindowSubclass(
                self.hwnd,
                Some(listview_subclass_proc),
                1,
                main_hwnd as usize,
            );
        }
    }

    pub fn get_selection_count(&self) -> usize {
        self.get_selected_indices().len()
    }

    pub fn get_item_count(&self) -> i32 {
        unsafe { SendMessageW(self.hwnd, LVM_GETITEMCOUNT, 0, 0) as i32 }
    }

    pub fn deselect_all(&self) {
        let selected = self.get_selected_indices();
        for idx in selected {
            self.set_selected(idx as i32, false);
        }
    }

    pub fn set_selected(&self, index: i32, selected: bool) {
        let state = if selected { LVIS_SELECTED } else { 0 };
        let mask = LVIS_SELECTED;
        let mut item = LVITEMW {
            state,
            stateMask: mask,
            ..Default::default()
        };
        unsafe {
            SendMessageW(self.hwnd, LVM_SETITEMSTATE, index as usize, &mut item as *mut _ as isize);
        }
    }

    pub fn set_sort_indicator(&self, column_index: i32, ascending: bool) {
        unsafe {
            let header = SendMessageW(self.hwnd, LVM_GETHEADER, 0, 0) as HWND;
            if header.is_null() {
                return;
            }

            for i in 0..11 {
                let mut hd_item: HDITEMW = std::mem::zeroed();
                hd_item.mask = HDI_FORMAT;

                let result = SendMessageW(
                    header,
                    HDM_GETITEMW,
                    i as usize,
                    &mut hd_item as *mut _ as isize,
                );

                if result == 0 {
                    continue;
                }

                hd_item.fmt &= !(HDF_SORTUP | HDF_SORTDOWN);

                if i == column_index {
                    hd_item.fmt |= if ascending { HDF_SORTUP } else { HDF_SORTDOWN };
                }

                SendMessageW(
                    header,
                    HDM_SETITEMW,
                    i as usize,
                    &hd_item as *const _ as isize,
                );
            }
        }
    }

    pub fn get_subitem_rect(&self, row: i32, col: i32) -> RECT {
        let mut rect: RECT = unsafe { std::mem::zeroed() };
        rect.top = col; 
        rect.left = LVIR_BOUNDS as i32;
        unsafe {
            SendMessageW(self.hwnd, LVM_GETSUBITEMRECT, row as usize, &mut rect as *mut _ as isize);
        }
        rect
    }

    pub fn set_font(&self, hfont: crate::types::HFONT) {
        unsafe {
            SendMessageW(self.hwnd, WM_SETFONT, hfont as usize, 1);
        }
    }

    pub fn update_columns(&self) {
        self.columns.update(ListView::new(self.hwnd));
        self.update_empty_label_position();
    }

    fn update_empty_label_position(&self) {
        unsafe {
            let mut list_rect: RECT = std::mem::zeroed();
            GetWindowRect(self.hwnd, &mut list_rect);
            
            let parent = GetParent(self.hwnd);
            if parent.is_null() { return; }
            
            let mut pt_top_left = POINT { x: list_rect.left, y: list_rect.top };
            let mut pt_bottom_right = POINT { x: list_rect.right, y: list_rect.bottom };
            ScreenToClient(parent, &mut pt_top_left);
            ScreenToClient(parent, &mut pt_bottom_right);
            
            let list_width = pt_bottom_right.x - pt_top_left.x;
            let list_height = pt_bottom_right.y - pt_top_left.y;
            
            const LABEL_WIDTH: i32 = 300;
            const LABEL_HEIGHT: i32 = 20;
            let label_x = pt_top_left.x + (list_width - LABEL_WIDTH) / 2;
            let label_y = pt_top_left.y + (list_height - LABEL_HEIGHT) / 2;
            
            SetWindowPos(
                self.hwnd_empty_label,
                std::ptr::null_mut(),
                label_x,
                label_y,
                LABEL_WIDTH,
                LABEL_HEIGHT,
                SWP_NOZORDER,
            );
        }
    }

    pub fn clear_all(&self) {
        self.set_item_count(0);
    }

    #[inline]
    pub fn empty_label_hwnd(&self) -> HWND {
        self.hwnd_empty_label
    }

    fn update_empty_state(&self) {
        let count = self.get_item_count();
        let cmd = if count == 0 { SW_SHOW } else { SW_HIDE };
        unsafe {
            ShowWindow(self.hwnd_empty_label, cmd);
        }
    }
}

impl Component for FileListView {
    unsafe fn create(&mut self, _parent: HWND) -> Result<(), String> {
        Ok(())
    }

    fn hwnd(&self) -> Option<HWND> {
        Some(self.hwnd)
    }

    unsafe fn on_resize(&mut self, rect: &RECT) {
        unsafe {
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;

            SetWindowPos(
                self.hwnd,
                std::ptr::null_mut(),
                rect.left,
                rect.top,
                width,
                height,
                SWP_NOZORDER,
            );

            self.update_columns();

            const LABEL_WIDTH: i32 = 300;
            const LABEL_HEIGHT: i32 = 20;
            let label_x = rect.left + (width - LABEL_WIDTH) / 2;
            let label_y = rect.top + (height - LABEL_HEIGHT) / 2;
            SetWindowPos(
                self.hwnd_empty_label,
                std::ptr::null_mut(),
                label_x,
                label_y,
                LABEL_WIDTH,
                LABEL_HEIGHT,
                SWP_NOZORDER,
            );
        }
    }

    unsafe fn on_theme_change(&mut self, is_dark: bool) {
        self.set_theme(is_dark);
    }
}

#[derive(Clone, Copy)]
enum RatioTier {
    Ultra,
    Good,
    Moderate,
    Negligible,
}

#[inline]
fn get_ratio_tier(ratio: f32) -> RatioTier {
    if ratio > 50.0 {
        RatioTier::Ultra
    } else if ratio >= 20.0 {
        RatioTier::Good
    } else if ratio >= 5.0 {
        RatioTier::Moderate
    } else {
        RatioTier::Negligible
    }
}

#[inline]
fn tier_to_color(tier: RatioTier, is_dark: bool) -> COLORREF {
    match (tier, is_dark) {
        (RatioTier::Ultra, false) => 0x0000A000,
        (RatioTier::Ultra, true) => 0x0080FF00,
        (RatioTier::Good, false) => 0x00C86400,
        (RatioTier::Good, true) => 0x00FFC850,
        (RatioTier::Moderate, false) => 0x000064C8,
        (RatioTier::Moderate, true) => 0x0000D7FF,
        (RatioTier::Negligible, false) => 0x00808080,
        (RatioTier::Negligible, true) => 0x00A0A0A0,
    }
}

#[repr(C)]
struct NMHEADER {
    hdr: NMHDR,
    item: i32,
    button: i32,
    change: *mut HDITEMW,
}

#[repr(C)]
struct HDITEMW {
    mask: u32,
    cxy: i32,
    psz_text: *mut u16,
    hbm: isize,
    cch_text_max: i32,
    fmt: i32,
    l_param: isize,
    i_image: i32,
    i_order: i32,
    type_: u32,
    pv_filter: *mut std::ffi::c_void,
    state: u32,
}

pub unsafe fn handle_listview_customdraw(
    _list_hwnd: HWND, 
    lparam: LPARAM, 
    is_dark: bool,
    items: &[BatchItem],
    filtered_items: &[usize],
    state: ProcessingState,
) -> Option<LRESULT> {
    unsafe {
        let nmlvcd = &mut *(lparam as *mut NMLVCUSTOMDRAW);
        let draw_stage = nmlvcd.nmcd.dwDrawStage;

        if draw_stage == CDDS_PREPAINT {
            return Some(CDRF_NOTIFYITEMDRAW as LRESULT);
        }

        if draw_stage == CDDS_ITEMPREPAINT {
            return Some(CDRF_NOTIFYSUBITEMDRAW as LRESULT);
        }

        // Let the list paint the row background and selection before drawing icons.
        const CDRF_NOTIFYPOSTPAINT: u32 = 0x10;
        const CDDS_ITEMPOSTPAINT: u32 = CDDS_ITEM | 2;
        if nmlvcd.i_sub_item == columns::START {
            if draw_stage == (CDDS_ITEMPREPAINT | CDDS_SUBITEM) {
                return Some(CDRF_NOTIFYPOSTPAINT as LRESULT);
            }
            if draw_stage == (CDDS_ITEMPOSTPAINT | CDDS_SUBITEM) {
                let draw = &nmlvcd.nmcd;
                let index = *filtered_items.get(draw.dwItemSpec)?;
                let item = items.get(index)?;
                SetBkMode(draw.hdc, TRANSPARENT as i32);
                for (action, mut rect) in row_actions(draw.rc, state, &item.status) {
                    let mut buf = [0; 2];
                    let icon = action.icon().encode_utf16(&mut buf);
                    DrawTextW(draw.hdc, icon.as_ptr(), icon.len() as i32, &mut rect,
                              DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
                return Some(CDRF_DODEFAULT as LRESULT);
            }
        }

        if (draw_stage & (CDDS_ITEMPREPAINT | CDDS_SUBITEM)) == (CDDS_ITEMPREPAINT | CDDS_SUBITEM) {
            let sub_item = nmlvcd.i_sub_item;
            let row = nmlvcd.nmcd.dwItemSpec as usize;

            if sub_item == columns::RATIO {
                if row < filtered_items.len() {
                    if let Some(item) = items.get(filtered_items[row]) {
                        let ratio = crate::utils::calculate_saved_percentage(item.logical_size, item.disk_size) as f32;
                        let tier = get_ratio_tier(ratio);
                        let color = tier_to_color(tier, is_dark);

                        SetTextColor(nmlvcd.nmcd.hdc, color);
                        SetBkMode(nmlvcd.nmcd.hdc, TRANSPARENT as i32);
                        nmlvcd.clr_text = color;

                        return Some(CDRF_NEWFONT as LRESULT);
                    }
                }
            }

            let default_color = if is_dark {
                crate::ui::theme::COLOR_LIST_TEXT_DARK
            } else {
                crate::ui::theme::COLOR_LIST_TEXT_LIGHT
            };
            
            SetTextColor(nmlvcd.nmcd.hdc, default_color);
            nmlvcd.clr_text = default_color;

            return Some(CDRF_NEWFONT as LRESULT);
        }

        None
    }
}

unsafe extern "system" fn listview_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uidsubclass: usize,
    dwrefdata: usize,
) -> LRESULT { unsafe {
    let main_hwnd = dwrefdata as HWND;
    let is_dark = crate::ui::theme::is_app_dark_mode(main_hwnd);

    if crate::ui::input::handle_subclass_dispatch(hwnd, umsg, wparam) {
        return 0;
    }

    if umsg == WM_NOTIFY {
        let nmhdr = &*(lparam as *const NMHDR);
        ListColumns::on_header_notify(main_hwnd, nmhdr.code);

        const HDN_ITEMCHANGINGW: u32 = HDN_FIRST - 20;
        const HDN_ITEMCHANGINGA: u32 = HDN_FIRST;
        const HDI_WIDTH: u32 = 1;
        if matches!(nmhdr.code, HDN_ITEMCHANGINGW | HDN_ITEMCHANGINGA |
                    HDN_DIVIDERDBLCLICKW | HDN_DIVIDERDBLCLICKA) {
            let header = &*(lparam as *const NMHEADER);
            if header.item == columns::START {
                // Native autosizing cannot measure the custom-drawn icons.
                if matches!(nmhdr.code, HDN_DIVIDERDBLCLICKW | HDN_DIVIDERDBLCLICKA) {
                    let width = COLUMN_DEFS[columns::START as usize].1;
                    ListView::new(hwnd).set_column_width(columns::START, scale(width));
                    return 1;
                }
                if let Some(change) = header.change.as_mut() {
                    if change.mask & HDI_WIDTH != 0 {
                        // Reserve three usable slots even while only two are visible.
                        change.cxy = change.cxy.max(3 * scale(24));
                    }
                }
            }
        }

        if nmhdr.code == NM_CUSTOMDRAW {
            let header_hwnd = SendMessageW(hwnd, 0x101F, 0, 0) as HWND; 
            let is_from_header = nmhdr.hwndFrom == header_hwnd;

            if is_from_header {
                let nmcd = &mut *(lparam as *mut NMCUSTOMDRAW);
                if let Some(result) = crate::ui::theme::handle_flat_header_customdraw(header_hwnd, nmcd, is_dark) {
                    return result;
                }
            } else if nmhdr.hwndFrom == hwnd {
                let nmlvcd = &mut *(lparam as *mut NMLVCUSTOMDRAW);
                let draw_stage = nmlvcd.nmcd.dwDrawStage;

                if draw_stage == CDDS_PREPAINT {
                    return CDRF_NOTIFYITEMDRAW as LRESULT;
                }

                if draw_stage == CDDS_ITEMPREPAINT {
                    return CDRF_NOTIFYSUBITEMDRAW as LRESULT;
                }

                if draw_stage == (CDDS_ITEMPREPAINT | CDDS_SUBITEM) {
                    // Ratio color logic is now handled in handle_listview_customdraw 
                    // which is called from the main window proc to have access to the items vector.
                    // This subclass proc only handles the header styling here now.
                    return CDRF_DODEFAULT as LRESULT;
                }
            }
        }
    }

    DefSubclassProc(hwnd, umsg, wparam, lparam)
}}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_actions_stay_with_their_icons_after_resizing() {
        use RowAction::*;
        let cell = RECT { left: 40, top: 0, right: 40 + scale(160), bottom: 20 };
        let actions = |state, status| {
            row_actions(cell, state, &status).map(|(action, _)| action).collect::<Vec<_>>()
        };
        assert_eq!(actions(ProcessingState::Idle, BatchStatus::Pending), [Watch, Start]);
        assert_eq!(actions(ProcessingState::Paused, BatchStatus::Processing), [Watch, Resume, Stop]);
        assert_eq!(actions(ProcessingState::Running, BatchStatus::Complete), [Watch]);

        for width in [scale(72), scale(110), scale(160)] {
            let cell = RECT { right: cell.left + width, ..cell };
            let slots: Vec<_> = row_actions(cell, ProcessingState::Running, &BatchStatus::Processing).collect();
            let slot_width = scale(32).min(width / 3);
            assert_eq!(slots[1].0, Pause);
            assert_eq!(slots[2].0, Stop);
            assert_eq!(slots[2].1.left, cell.left + 2 * slot_width);
            assert_eq!(slots[2].1.right, cell.left + 3 * slot_width);
        }
    }
}
