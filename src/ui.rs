use std::ffi::{c_void, OsString};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
    FillRect, FrameRect, GetDC, GetTextExtentPoint32W, GetWindowDC, InvalidateRect, ReleaseDC,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, UpdateWindow, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FF_DONTCARE, FW_NORMAL, HBRUSH,
    HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, SetWindowTheme, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDDS_SUBITEM,
    CDRF_DODEFAULT, CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYSUBITEMDRAW, DRAWITEMSTRUCT,
    ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, LVCF_SUBITEM, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW,
    LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_INSERTITEMW,
    LVM_SETBKCOLOR, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETITEMTEXTW,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVNI_SELECTED, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
    LVS_NOCOLUMNHEADER, LVS_REPORT, LVS_SINGLESEL, MEASUREITEMSTRUCT, NMHDR, NMLVCUSTOMDRAW,
    NM_CUSTOMDRAW, NM_DBLCLK, ODS_SELECTED, ODT_MENU, WC_LISTVIEWW,
};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, SetFocus, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateAcceleratorTableW, CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyAcceleratorTable, DestroyIcon, DestroyWindow, DispatchMessageW, DrawIcon, DrawMenuBar,
    GetClientRect, GetMenu, GetMenuItemCount, GetMessageW, GetWindowLongPtrW, GetWindowRect,
    InsertMenuItemW, KillTimer, LoadCursorW, LoadImageW, MoveWindow, PostMessageW, PostQuitMessage,
    RegisterClassExW, SendMessageW, SetForegroundWindow, SetMenu, SetMenuInfo, SetTimer,
    SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateAcceleratorW, TranslateMessage, ACCEL,
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, FCONTROL, FVIRTKEY, GWLP_USERDATA, HICON,
    HMENU, ICON_BIG, ICON_SMALL, IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, MENUINFO, MENUITEMINFOW,
    MFS_DISABLED, MF_OWNERDRAW, MIIM_DATA, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_SUBMENU,
    MIM_APPLYTOSUBMENUS, MIM_BACKGROUND, MSG, SW_SHOW, WM_APP, WM_CLOSE, WM_COMMAND, WM_CREATE,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP,
    WM_MEASUREITEM, WM_NCDESTROY, WM_NCPAINT, WM_NOTIFY, WM_PAINT, WM_SETFONT,
    WM_SETICON, WM_SIZE, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN,
    WS_OVERLAPPEDWINDOW, WS_POPUP, WS_SYSMENU, WS_VISIBLE,
};

use rsfv::checksum::Algorithm;
use rsfv::sfv;
use rsfv::text::{io_error_text, push_millis, push_usize};
use rsfv::verify::{self, Progress, RowStatus, VerifyInput, VerifyOptions, VerifyResult};

#[path = "theme.rs"]
mod theme;
use theme::{
    colorref, ACCENT, BAD_COLOR, BG, BG_LIGHT, GRID, MISSING_COLOR, OK_COLOR, TEXT, TEXT_DIM,
};

const WM_APP_VERIFY_DONE: u32 = WM_APP + 1;
const WM_APP_VERIFY_PROGRESS: u32 = WM_APP + 2;
const WM_APP_CREATE_DONE: u32 = WM_APP + 3;

const ID_FILE_OPEN: usize = 1001;
const ID_FILE_CREATE: usize = 1002;
const ID_FILE_EXIT: usize = 1003;
const ID_HELP_ABOUT: usize = 2001;

const TICK_ID: usize = 1;

const COLUMN_TITLES: [&str; 4] = ["Name", "Expected", "Actual", "Status"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Accent,
    Ok,
    Bad,
}

struct Entry {
    path: PathBuf,
    display: String,
    expected: String,
    actual: Option<String>,
    status: RowStatus,
}

struct Ui {
    hwnd: HWND,
    list: HWND,
    lbl_completed: HWND,
    lbl_bad: HWND,
    lbl_missing: HWND,
    lbl_ok: HWND,
    lbl_time: HWND,
    lbl_status: HWND,
    font: HFONT,
    brush_bg: HBRUSH,
    brush_bg_light: HBRUSH,
    brush_grid: HBRUSH,
    brush_accent: HBRUSH,
    brush_ok: HBRUSH,
    brush_bad: HBRUSH,
    icon_big: HICON,
    icon_small: HICON,
    entries: Vec<Entry>,
    algorithm: Algorithm,
    dpi: u32,
    completed: usize,
    started: Option<Instant>,
    busy: bool,
    verify_cancel: Option<Arc<AtomicBool>>,
    progress_posted: usize,
    progress_rect: RECT,
    header_rect: RECT,
    col_widths: [i32; 4],
    progress_tone: Tone,
    status_color: u32,
    initial: Option<PathBuf>,
}

impl Ui {
    fn new(initial: Option<PathBuf>) -> Self {
        unsafe {
            Self {
                hwnd: null_mut(),
                list: null_mut(),
                lbl_completed: null_mut(),
                lbl_bad: null_mut(),
                lbl_missing: null_mut(),
                lbl_ok: null_mut(),
                lbl_time: null_mut(),
                lbl_status: null_mut(),
                font: null_mut(),
                brush_bg: CreateSolidBrush(colorref(BG)),
                brush_bg_light: CreateSolidBrush(colorref(BG_LIGHT)),
                brush_grid: CreateSolidBrush(colorref(GRID)),
                brush_accent: CreateSolidBrush(colorref(ACCENT)),
                brush_ok: CreateSolidBrush(colorref(OK_COLOR)),
                brush_bad: CreateSolidBrush(colorref(BAD_COLOR)),
                icon_big: null_mut(),
                icon_small: null_mut(),
                entries: Vec::new(),
                algorithm: Algorithm::Crc32,
                dpi: GetDpiForSystem(),
                completed: 0,
                started: None,
                busy: false,
                verify_cancel: None,
                progress_posted: 0,
                progress_rect: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                header_rect: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                col_widths: [0; 4],
                progress_tone: Tone::Accent,
                status_color: colorref(TEXT),
                initial,
            }
        }
    }

    fn cancel_verify(&mut self) {
        if let Some(flag) = self.verify_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn brush_for_tone(&self) -> HBRUSH {
        match self.progress_tone {
            Tone::Accent => self.brush_accent,
            Tone::Ok => self.brush_ok,
            Tone::Bad => self.brush_bad,
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        unsafe {
            for brush in [
                self.brush_bg,
                self.brush_bg_light,
                self.brush_grid,
                self.brush_accent,
                self.brush_ok,
                self.brush_bad,
            ] {
                if !brush.is_null() {
                    DeleteObject(brush);
                }
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.icon_big.is_null() {
                DestroyIcon(self.icon_big);
            }
            if !self.icon_small.is_null() && self.icon_small != self.icon_big {
                DestroyIcon(self.icon_small);
            }
        }
    }
}

pub fn run(initial: Option<PathBuf>) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let controls = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES,
        };
        InitCommonControlsEx(&controls);

        let hinstance = GetModuleHandleW(null());
        let class_name = to_wide("RSFVMainWindow");
        let window_title = to_wide("RSFV");
        let cursor = LoadCursorW(null_mut(), IDC_ARROW);

        let mut ui = Box::new(Ui::new(initial));
        ui.icon_big = load_icon(32);
        ui.icon_small = load_icon(16);

        let window_class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: ui.icon_big,
            hCursor: cursor,
            hbrBackground: ui.brush_bg,
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: ui.icon_small,
        };
        RegisterClassExW(&window_class);
        register_about_class(hinstance, ui.brush_bg, cursor, ui.icon_big);

        let ui_ptr = Box::into_raw(ui);

        let system_dpi = GetDpiForSystem();
        let initial_width = dpi_scale(1100, system_dpi);
        let initial_height = dpi_scale(680, system_dpi);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            initial_width,
            initial_height,
            null_mut(),
            null_mut(),
            hinstance,
            ui_ptr as *const c_void,
        );

        if hwnd.is_null() {
            drop(Box::from_raw(ui_ptr));
            return;
        }

        let dark = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        if !(*ui_ptr).icon_big.is_null() {
            SendMessageW(
                hwnd,
                WM_SETICON,
                ICON_BIG as usize,
                (*ui_ptr).icon_big as isize,
            );
        }
        if !(*ui_ptr).icon_small.is_null() {
            SendMessageW(
                hwnd,
                WM_SETICON,
                ICON_SMALL as usize,
                (*ui_ptr).icon_small as isize,
            );
        }

        let accelerators = [
            ACCEL {
                fVirt: FCONTROL | FVIRTKEY,
                key: b'O' as u16,
                cmd: ID_FILE_OPEN as u16,
            },
            ACCEL {
                fVirt: FCONTROL | FVIRTKEY,
                key: b'N' as u16,
                cmd: ID_FILE_CREATE as u16,
            },
        ];
        let haccel = CreateAcceleratorTableW(accelerators.as_ptr(), accelerators.len() as i32);

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if TranslateAcceleratorW(hwnd, haccel, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }

        if !haccel.is_null() {
            DestroyAcceleratorTable(haccel);
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let create = lparam as *const CREATESTRUCTW;
            let ui_ptr = (*create).lpCreateParams as *mut Ui;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ui_ptr as isize);
            (*ui_ptr).hwnd = hwnd;
            let dpi = GetDpiForWindow(hwnd);
            (*ui_ptr).dpi = if dpi == 0 { 96 } else { dpi };
            create_children(&mut *ui_ptr);
            layout(&mut *ui_ptr);
            let menu = create_menu(&*ui_ptr);
            SetMenu(hwnd, menu);
            DrawMenuBar(hwnd);

            if let Some(path) = (*ui_ptr).initial.take() {
                open_checksum(&mut *ui_ptr, path);
            }
            0
        }
        WM_MEASUREITEM => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() && measure_menu(&*ui_ptr, lparam) {
                return 1;
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_DRAWITEM => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() && draw_menu(&*ui_ptr, lparam) {
                return 1;
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_SIZE => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() {
                layout(&mut *ui_ptr);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if ui_ptr.is_null() {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            }
            let ui = &mut *ui_ptr;
            match id {
                ID_FILE_OPEN => open_dialog(ui),
                ID_FILE_CREATE => create_dialog(ui),
                ID_FILE_EXIT => {
                    ui.cancel_verify();
                    DestroyWindow(hwnd);
                }
                ID_HELP_ABOUT => show_about(ui),
                _ => {}
            }
            0
        }
        WM_TIMER => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() && (*ui_ptr).busy {
                update_progress_label(&mut *ui_ptr);
            }
            0
        }
        WM_APP_VERIFY_PROGRESS => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() {
                let ui = &mut *ui_ptr;
                ui.progress_posted = lparam as usize;
                update_progress_label(ui);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_APP_VERIFY_DONE => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if ui_ptr.is_null() {
                return 0;
            }
            let ui = &mut *ui_ptr;
            let result = *Box::from_raw(lparam as *mut VerifyResult);
            ui.busy = false;
            ui.verify_cancel = None;
            ui.started = None;
            KillTimer(hwnd, TICK_ID);

            let list = ui.list;
            for outcome in &result.rows {
                let actual;
                let status;
                if let Some(entry) = ui.entries.get_mut(outcome.index) {
                    entry.status = outcome.status.clone();
                    entry.actual = outcome.actual.clone();
                    actual = entry.actual.clone().unwrap_or_else(|| String::from("-"));
                    status = status_text(&entry.status);
                } else {
                    continue;
                }
                set_subitem(list, outcome.index as i32, 2, &actual);
                set_subitem(list, outcome.index as i32, 3, &status);
            }

            let total = ui.entries.len();
            ui.completed = result.rows.len();
            ui.progress_posted = total;
            let problems = result.summary.mismatch + result.summary.missing + result.summary.errors;
            ui.progress_tone = if problems == 0 { Tone::Ok } else { Tone::Bad };
            ui.status_color = if problems == 0 {
                colorref(OK_COLOR)
            } else if result.summary.mismatch + result.summary.errors > 0 {
                colorref(BAD_COLOR)
            } else {
                colorref(MISSING_COLOR)
            };

            update_counts(ui, ui.completed);
            set_text(ui.lbl_time, &time_text(result.elapsed, 3));
            set_text(ui.lbl_status, &result.summary.text());
            set_text(ui.hwnd, "RSFV - Finished");
            InvalidateRect(list, null(), 0);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_APP_CREATE_DONE => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if ui_ptr.is_null() {
                return 0;
            }
            let ui = &mut *ui_ptr;
            let payload = *Box::from_raw(lparam as *mut Result<(PathBuf, usize), String>);
            ui.busy = false;

            match payload {
                Ok((path, count)) => {
                    let mut text = String::from("Wrote ");
                    push_usize(&mut text, count);
                    text.push_str(" checksums to ");
                    text.push_str(&path.to_string_lossy());
                    set_text(ui.lbl_status, &text);
                }
                Err(error) => {
                    set_text(ui.lbl_status, "Create failed");
                    let mut text = String::from("Failed to create checksum file:\n\n");
                    text.push_str(&error);
                    show_dark_message(ui, "Create failed", &text);
                }
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if ui_ptr.is_null() {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            }
            let ui = &*ui_ptr;
            let hdc = wparam as *mut c_void;
            let child = lparam as HWND;
            let (ok, bad, missing) = counts(ui);
            let color = if child == ui.lbl_status {
                ui.status_color
            } else if child == ui.lbl_ok && ok > 0 {
                colorref(OK_COLOR)
            } else if child == ui.lbl_bad && bad > 0 {
                colorref(BAD_COLOR)
            } else if child == ui.lbl_missing && missing > 0 {
                colorref(MISSING_COLOR)
            } else {
                colorref(TEXT)
            };
            SetTextColor(hdc, color);
            SetBkColor(hdc, colorref(BG));
            ui.brush_bg as LRESULT
        }
        WM_NOTIFY => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() {
                let ui = &*ui_ptr;
                let header = lparam as *const NMHDR;
                if !header.is_null() {
                    if (*header).code == NM_CUSTOMDRAW && (*header).hwndFrom == ui.list {
                        return custom_draw(ui, lparam);
                    }
                    if (*header).code == NM_DBLCLK && (*header).hwndFrom == ui.list {
                        open_selected_file(ui);
                        return 0;
                    }
                }
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_PAINT => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut paint);
            if !ui_ptr.is_null() {
                paint_header(&*ui_ptr, hdc);
                paint_progress(&*ui_ptr, hdc);
            }
            EndPaint(hwnd, &paint);
            0
        }
        WM_NCPAINT => {
            let result = DefWindowProcW(hwnd, message, wparam, lparam);
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() && !GetMenu(hwnd).is_null() {
                let ui = &*ui_ptr;
                let mut window_rect: RECT = std::mem::zeroed();
                let mut client_origin = POINT { x: 0, y: 0 };
                GetWindowRect(hwnd, &mut window_rect);
                ClientToScreen(hwnd, &mut client_origin);
                let client_top = client_origin.y - window_rect.top;
                let line = RECT {
                    left: 0,
                    top: client_top - 1,
                    right: window_rect.right - window_rect.left,
                    bottom: client_top,
                };
                let hdc = GetWindowDC(hwnd);
                FillRect(hdc, &line, ui.brush_bg_light);
                ReleaseDC(hwnd, hdc);
            }
            result
        }
        WM_CLOSE => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() {
                (*ui_ptr).cancel_verify();
            }
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_NCDESTROY => {
            let ui_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ui;
            if !ui_ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let mut ui = Box::from_raw(ui_ptr);
                ui.cancel_verify();
                drop(ui);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn create_children(ui: &mut Ui) {
    let hinstance = unsafe { GetModuleHandleW(null()) };

    let face = to_wide("Segoe UI");
    ui.font = unsafe {
        CreateFontW(
            -dpi_scale(16, ui.dpi),
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        )
    };

    ui.lbl_completed = create_static(ui.hwnd, "Completed Files: 0/0 (0%)", hinstance);
    ui.lbl_bad = create_static(ui.hwnd, "Bad: 0", hinstance);
    ui.lbl_missing = create_static(ui.hwnd, "Missing: 0", hinstance);
    ui.lbl_ok = create_static(ui.hwnd, "OK: 0", hinstance);
    ui.lbl_time = create_static(ui.hwnd, "Time: -", hinstance);
    ui.lbl_status = create_static(ui.hwnd, "Open a checksum file to verify.", hinstance);

    for label in [
        ui.lbl_completed,
        ui.lbl_bad,
        ui.lbl_missing,
        ui.lbl_ok,
        ui.lbl_time,
        ui.lbl_status,
    ] {
        unsafe {
            SendMessageW(label, WM_SETFONT, ui.font as usize, 1);
        }
    }

    ui.list = unsafe {
        CreateWindowExW(
            0,
            WC_LISTVIEWW,
            null(),
            WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_NOCOLUMNHEADER | LVS_SINGLESEL,
            0,
            0,
            10,
            10,
            ui.hwnd,
            null_mut(),
            hinstance,
            null_mut(),
        )
    };

    unsafe {
        SendMessageW(ui.list, WM_SETFONT, ui.font as usize, 1);
        SendMessageW(
            ui.list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize,
        );
        SendMessageW(ui.list, LVM_SETBKCOLOR, 0, colorref(BG) as isize);
        SendMessageW(ui.list, LVM_SETTEXTCOLOR, 0, colorref(TEXT) as isize);
        SendMessageW(ui.list, LVM_SETTEXTBKCOLOR, 0, colorref(BG) as isize);

        let dark = to_wide("DarkMode_Explorer");
        SetWindowTheme(ui.list, dark.as_ptr(), null());
    }

    add_column(ui.list, 0, COLUMN_TITLES[0], dpi_scale(320, ui.dpi));
    add_column(ui.list, 1, COLUMN_TITLES[1], dpi_scale(300, ui.dpi));
    add_column(ui.list, 2, COLUMN_TITLES[2], dpi_scale(300, ui.dpi));
    add_column(ui.list, 3, COLUMN_TITLES[3], dpi_scale(240, ui.dpi));
}

fn custom_draw(ui: &Ui, lparam: LPARAM) -> LRESULT {
    unsafe {
        let draw = lparam as *mut NMLVCUSTOMDRAW;
        if draw.is_null() {
            return CDRF_DODEFAULT as LRESULT;
        }
        let stage = (*draw).nmcd.dwDrawStage;
        if stage == CDDS_PREPAINT {
            return CDRF_NOTIFYITEMDRAW as LRESULT;
        }
        if stage == CDDS_ITEMPREPAINT {
            return CDRF_NOTIFYSUBITEMDRAW as LRESULT;
        }
        if stage & CDDS_SUBITEM == 0 {
            return CDRF_DODEFAULT as LRESULT;
        }

        let item = (*draw).nmcd.dwItemSpec;
        let subitem = (*draw).iSubItem;
        let color = match subitem {
            2 => colorref(TEXT_DIM),
            3 => ui
                .entries
                .get(item)
                .map(|entry| match &entry.status {
                    RowStatus::Ok => colorref(OK_COLOR),
                    RowStatus::Mismatch => colorref(BAD_COLOR),
                    RowStatus::Missing => colorref(MISSING_COLOR),
                    RowStatus::Error(_) => colorref(BAD_COLOR),
                    RowStatus::Pending => colorref(TEXT_DIM),
                })
                .unwrap_or_else(|| colorref(TEXT_DIM)),
            _ => colorref(TEXT),
        };
        (*draw).clrTextBk = colorref(BG);
        (*draw).clrText = color;
        SetTextColor((*draw).nmcd.hdc, color);

        CDRF_NEWFONT as LRESULT
    }
}

fn dpi_scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

fn create_static(parent: HWND, text: &str, hinstance: HINSTANCE) -> HWND {
    let class_name = to_wide("STATIC");
    let text = to_wide(text);
    unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            text.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            10,
            10,
            parent,
            null_mut(),
            hinstance,
            null_mut(),
        )
    }
}

struct MenuPaint {
    label: Vec<u16>,
    accel: Vec<u16>,
    separator: bool,
    bar: bool,
}

fn menu_paint(label: &str, accel: &str, separator: bool, bar: bool) -> usize {
    Box::into_raw(Box::new(MenuPaint {
        label: to_wide(label),
        accel: if accel.is_empty() {
            Vec::new()
        } else {
            to_wide(accel)
        },
        separator,
        bar,
    })) as usize
}

fn create_menu(ui: &Ui) -> HMENU {
    unsafe {
        let menu = CreateMenu();
        let file_menu = CreatePopupMenu();
        append_menu_item(file_menu, ID_FILE_OPEN, "Open checksum file...", "Ctrl+O");
        append_menu_item(
            file_menu,
            ID_FILE_CREATE,
            "Create checksum file...",
            "Ctrl+N",
        );
        append_menu_separator(file_menu);
        append_menu_item(file_menu, ID_FILE_EXIT, "Exit", "");
        append_popup(menu, file_menu, "File");

        let help_menu = CreatePopupMenu();
        append_menu_item(help_menu, ID_HELP_ABOUT, "About RSFV", "");
        append_popup(menu, help_menu, "Help");

        let info = MENUINFO {
            cbSize: std::mem::size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS,
            dwStyle: 0,
            cyMax: 0,
            hbrBack: ui.brush_bg_light,
            dwContextHelpID: 0,
            dwMenuData: 0,
        };
        SetMenuInfo(menu, &info);
        menu
    }
}

fn append_menu_item(menu: HMENU, id: usize, label: &str, accel: &str) {
    insert_owner_item(menu, id, menu_paint(label, accel, false, false), false);
}

fn append_menu_separator(menu: HMENU) {
    insert_owner_item(menu, 0, menu_paint("", "", true, false), true);
}

fn insert_owner_item(menu: HMENU, id: usize, data: usize, disabled: bool) {
    unsafe {
        let position = GetMenuItemCount(menu) as u32;
        let mut info: MENUITEMINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_ID | MIIM_FTYPE | MIIM_DATA | MIIM_STATE;
        info.fType = MF_OWNERDRAW;
        info.fState = if disabled { MFS_DISABLED } else { 0 };
        info.wID = id as u32;
        info.dwItemData = data;
        InsertMenuItemW(menu, position, 1, &info);
    }
}

fn append_popup(menu: HMENU, submenu: HMENU, label: &str) {
    unsafe {
        let position = GetMenuItemCount(menu) as u32;
        let mut info: MENUITEMINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_FTYPE | MIIM_SUBMENU | MIIM_DATA;
        info.fType = MF_OWNERDRAW;
        info.hSubMenu = submenu;
        info.dwItemData = menu_paint(label, "", false, true);
        InsertMenuItemW(menu, position, 1, &info);
    }
}

fn measure_menu(ui: &Ui, lparam: LPARAM) -> bool {
    unsafe {
        let measure = lparam as *mut MEASUREITEMSTRUCT;
        if measure.is_null() || (*measure).CtlType != ODT_MENU {
            return false;
        }
        let data = (*measure).itemData as *const MenuPaint;
        if data.is_null() {
            return false;
        }
        let item = &*data;
        if item.separator {
            (*measure).itemWidth = dpi_scale(180, ui.dpi) as u32;
            (*measure).itemHeight = dpi_scale(9, ui.dpi) as u32;
            return true;
        }

        let hdc = GetDC(ui.hwnd);
        let old_font = SelectObject(hdc, ui.font);
        let mut size: SIZE = std::mem::zeroed();
        let label_len = item.label.len().saturating_sub(1) as i32;
        GetTextExtentPoint32W(hdc, item.label.as_ptr(), label_len, &mut size);
        let mut width = size.cx;
        if !item.accel.is_empty() {
            let accel_len = item.accel.len().saturating_sub(1) as i32;
            GetTextExtentPoint32W(hdc, item.accel.as_ptr(), accel_len, &mut size);
            width += size.cx + dpi_scale(32, ui.dpi);
        }
        SelectObject(hdc, old_font);
        ReleaseDC(ui.hwnd, hdc);

        let pad = if item.bar {
            dpi_scale(14, ui.dpi)
        } else {
            dpi_scale(28, ui.dpi)
        };
        (*measure).itemWidth = (width + pad) as u32;
        (*measure).itemHeight = dpi_scale(24, ui.dpi) as u32;
        true
    }
}

fn draw_menu(ui: &Ui, lparam: LPARAM) -> bool {
    unsafe {
        let draw = lparam as *mut DRAWITEMSTRUCT;
        if draw.is_null() || (*draw).CtlType != ODT_MENU {
            return false;
        }
        let data = (*draw).itemData as *const MenuPaint;
        if data.is_null() {
            return false;
        }
        let item = &*data;
        let hdc = (*draw).hDC;
        let rect = (*draw).rcItem;

        if item.separator {
            FillRect(hdc, &rect, ui.brush_bg_light);
            let top = rect.top + (rect.bottom - rect.top) / 2;
            let line = RECT {
                left: rect.left + dpi_scale(10, ui.dpi),
                top,
                right: rect.right - dpi_scale(10, ui.dpi),
                bottom: top + 1,
            };
            FillRect(hdc, &line, ui.brush_grid);
            return true;
        }

        let selected = (*draw).itemState & ODS_SELECTED != 0;
        FillRect(
            hdc,
            &rect,
            if selected {
                ui.brush_accent
            } else {
                ui.brush_bg_light
            },
        );

        let old_font = SelectObject(hdc, ui.font);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, colorref(TEXT));

        let mut text_rect = rect;
        if item.bar {
            DrawTextW(
                hdc,
                item.label.as_ptr(),
                -1,
                &mut text_rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        } else {
            text_rect.left += dpi_scale(12, ui.dpi);
            text_rect.right -= dpi_scale(8, ui.dpi);
            DrawTextW(
                hdc,
                item.label.as_ptr(),
                -1,
                &mut text_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        if !item.accel.is_empty() {
            SetTextColor(
                hdc,
                if selected {
                    colorref(TEXT)
                } else {
                    colorref(TEXT_DIM)
                },
            );
            let mut accel_rect = rect;
            accel_rect.left = accel_rect.right - dpi_scale(90, ui.dpi);
            accel_rect.right -= dpi_scale(12, ui.dpi);
            DrawTextW(
                hdc,
                item.accel.as_ptr(),
                -1,
                &mut accel_rect,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        SelectObject(hdc, old_font);
        true
    }
}

fn add_column(list: HWND, index: i32, title: &str, width: i32) {
    let mut title = to_wide(title);
    let mut column: LVCOLUMNW = unsafe { std::mem::zeroed() };
    column.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_SUBITEM;
    column.iSubItem = index;
    column.cx = width;
    column.pszText = title.as_mut_ptr();
    unsafe {
        SendMessageW(
            list,
            LVM_INSERTCOLUMNW,
            index as usize,
            &column as *const _ as isize,
        );
    }
}

fn clear_list(ui: &Ui) {
    unsafe {
        SendMessageW(ui.list, LVM_DELETEALLITEMS, 0, 0);
    }
}

fn insert_row(list: HWND, row: i32, entry: &Entry) {
    let name = to_wide(&entry.display);
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.mask = LVIF_TEXT;
    item.iItem = row;
    item.iSubItem = 0;
    item.pszText = name.as_ptr() as *mut u16;
    unsafe {
        SendMessageW(list, LVM_INSERTITEMW, 0, &item as *const _ as isize);
    }
    set_subitem(list, row, 1, &entry.expected);
    set_subitem(list, row, 2, entry.actual.as_deref().unwrap_or("-"));
    set_subitem(list, row, 3, &status_text(&entry.status));
}

fn set_subitem(list: HWND, row: i32, subitem: i32, text: &str) {
    let mut text = to_wide(text);
    let mut item: LVITEMW = unsafe { std::mem::zeroed() };
    item.iSubItem = subitem;
    item.pszText = text.as_mut_ptr();
    unsafe {
        SendMessageW(
            list,
            LVM_SETITEMTEXTW,
            row as usize,
            &item as *const _ as isize,
        );
    }
}

fn layout(ui: &mut Ui) {
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetClientRect(ui.hwnd, &mut rect);
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let d = ui.dpi;
    let pad = dpi_scale(8, d);
    let row_height = dpi_scale(20, d);
    let top = dpi_scale(6, d);

    unsafe {
        MoveWindow(ui.lbl_completed, pad, top, dpi_scale(260, d), row_height, 1);
        MoveWindow(
            ui.lbl_bad,
            pad + dpi_scale(270, d),
            top,
            dpi_scale(120, d),
            row_height,
            1,
        );
        MoveWindow(
            ui.lbl_missing,
            pad + dpi_scale(400, d),
            top,
            dpi_scale(140, d),
            row_height,
            1,
        );
        MoveWindow(
            ui.lbl_ok,
            pad,
            top + row_height,
            dpi_scale(140, d),
            row_height,
            1,
        );
        MoveWindow(
            ui.lbl_time,
            pad + dpi_scale(270, d),
            top + row_height,
            dpi_scale(240, d),
            row_height,
            1,
        );
    }

    let header_top = top + row_height * 2 + dpi_scale(8, d);
    let header_height = dpi_scale(26, d);
    let list_top = header_top + header_height;
    let band_height = dpi_scale(5, d);
    let band_gap = dpi_scale(8, d);
    let status_height = dpi_scale(24, d);
    let list_height = (height - list_top - band_gap - band_height - status_height - pad - 1)
        .max(dpi_scale(60, d));
    let outer_width = (width - pad * 2).max(dpi_scale(120, d));
    let list_width = (outer_width - 2).max(dpi_scale(118, d));

    ui.header_rect = RECT {
        left: pad,
        top: header_top,
        right: pad + outer_width,
        bottom: list_top,
    };

    let name_width = (list_width * 22 / 100).max(dpi_scale(150, d));
    let hash_width = (list_width * 28 / 100).max(dpi_scale(220, d));
    let status_width =
        (list_width - name_width - hash_width * 2 - dpi_scale(18, d)).max(dpi_scale(140, d));
    ui.col_widths = [name_width, hash_width, hash_width, status_width];

    unsafe {
        MoveWindow(ui.list, pad + 1, list_top, list_width, list_height, 1);
        for (index, column_width) in ui.col_widths.iter().enumerate() {
            SendMessageW(ui.list, LVM_SETCOLUMNWIDTH, index, *column_width as isize);
        }
    }

    let band_y = list_top + list_height + 1 + band_gap;
    ui.progress_rect = RECT {
        left: pad,
        top: band_y,
        right: pad + outer_width,
        bottom: band_y + band_height,
    };

    unsafe {
        MoveWindow(
            ui.lbl_status,
            pad,
            height - status_height,
            outer_width,
            status_height,
            1,
        );
    }
}

fn paint_header(ui: &Ui, hdc: *mut c_void) {
    let rect = ui.header_rect;
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }

    unsafe {
        FillRect(hdc, &rect, ui.brush_bg_light);
        let old_font = SelectObject(hdc, ui.font);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, colorref(TEXT_DIM));

        let mut left = rect.left + 1;
        for (index, title) in COLUMN_TITLES.iter().enumerate() {
            let width = ui.col_widths[index];
            let mut text_rect = RECT {
                left: left + dpi_scale(6, ui.dpi),
                top: rect.top,
                right: left + width - dpi_scale(8, ui.dpi),
                bottom: rect.bottom,
            };
            let title = to_wide(title);
            DrawTextW(
                hdc,
                title.as_ptr(),
                -1,
                &mut text_rect,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            left += width;
        }

        let bottom = RECT {
            left: rect.left,
            top: rect.bottom - 1,
            right: rect.right,
            bottom: rect.bottom,
        };
        FillRect(hdc, &bottom, ui.brush_grid);

        let frame = RECT {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: ui.progress_rect.top - dpi_scale(8, ui.dpi),
        };
        FrameRect(hdc, &frame, ui.brush_grid);
        SelectObject(hdc, old_font);
    }
}

fn paint_progress(ui: &Ui, hdc: *mut c_void) {
    let rect = ui.progress_rect;
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return;
    }

    unsafe {
        FillRect(hdc, &rect, ui.brush_grid);
    }

    let total = ui.entries.len();
    let done = ui.progress_posted.min(total);
    if total == 0 || done == 0 {
        return;
    }

    let width = rect.right - rect.left;
    let filled = width * done as i32 / total as i32;
    let fill = RECT {
        left: rect.left,
        top: rect.top,
        right: rect.left + filled,
        bottom: rect.bottom,
    };

    unsafe {
        FillRect(hdc, &fill, ui.brush_for_tone());
    }
}

fn open_selected_file(ui: &Ui) {
    unsafe {
        let index = SendMessageW(ui.list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
        if index < 0 {
            return;
        }
        let Some(entry) = ui.entries.get(index as usize) else {
            return;
        };
        let path = &entry.path;
        if path.exists() {
            let mut arg = OsString::from("/select,");
            arg.push(path.as_os_str());
            let verb = to_wide("open");
            let cmd = to_wide("explorer.exe");
            let args = wide_os(&arg);
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                null_mut(),
                verb.as_ptr(),
                cmd.as_ptr(),
                args.as_ptr(),
                null(),
                1,
            );
        } else if let Some(parent) = path.parent() {
            let target = if parent.exists() {
                parent
            } else {
                Path::new(".")
            };
            let _ = std::process::Command::new("explorer.exe")
                .arg(target.as_os_str())
                .spawn();
        }
    }
}

fn open_dialog(ui: &mut Ui) {
    if ui.busy {
        return;
    }
    if let Some(path) = pick_checksum_file(ui.hwnd) {
        open_checksum(ui, path);
    }
}

fn open_checksum(ui: &mut Ui, path: PathBuf) {
    match sfv::parse_checksum_file(&path) {
        Ok((algorithm, entries)) => {
            let base_dir = path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf();

            let rows: Vec<Entry> = entries
                .into_iter()
                .map(|entry| {
                    let file_path = sfv::resolve_path(&base_dir, &entry.filename);
                    Entry {
                        path: file_path,
                        display: entry.filename,
                        expected: entry.checksum,
                        actual: None,
                        status: RowStatus::Pending,
                    }
                })
                .collect();

            ui.algorithm = algorithm;
            ui.entries = rows;
            ui.completed = 0;
            ui.progress_posted = 0;
            ui.progress_tone = Tone::Accent;
            ui.status_color = colorref(TEXT);

            clear_list(ui);
            for (index, entry) in ui.entries.iter().enumerate() {
                insert_row(ui.list, index as i32, entry);
            }
            update_counts(ui, 0);
            set_text(ui.lbl_time, "Time: -");

            if ui.entries.is_empty() {
                set_text(ui.lbl_status, "No checksum entries found.");
                set_text(ui.hwnd, "RSFV");
                unsafe {
                    InvalidateRect(ui.hwnd, null(), 0);
                }
                return;
            }

            set_text(ui.lbl_status, "Starting...");
            set_text(ui.hwnd, "RSFV - Verifying 0%");
            unsafe {
                InvalidateRect(ui.hwnd, null(), 0);
            }
            start_verify(ui);
        }
        Err(error) => {
            set_text(ui.lbl_status, "Open failed");
            let mut text = String::from("Failed to read checksum file:\n\n");
            text.push_str(&io_error_text(&error));
            show_dark_message(ui, "Open failed", &text);
        }
    }
}

fn start_verify(ui: &mut Ui) {
    if ui.busy || ui.entries.is_empty() {
        return;
    }

    let inputs: Vec<VerifyInput> = ui
        .entries
        .iter()
        .enumerate()
        .map(|(index, entry)| VerifyInput {
            index,
            path: entry.path.clone(),
            expected: entry.expected.clone(),
        })
        .collect();

    let algorithm = ui.algorithm;
    let hwnd_value = ui.hwnd as isize;
    let cancel = Arc::new(AtomicBool::new(false));
    ui.busy = true;
    ui.started = Some(Instant::now());
    ui.verify_cancel = Some(cancel.clone());
    ui.progress_posted = 0;

    unsafe {
        SetTimer(ui.hwnd, TICK_ID, 100, None);
    }

    let sink: verify::ProgressSink = Arc::new(move |update: Progress| unsafe {
        PostMessageW(
            hwnd_value as HWND,
            WM_APP_VERIFY_PROGRESS,
            0,
            update.completed as isize,
        );
    });

    std::thread::spawn(move || {
        let result = verify::verify_all(
            inputs,
            VerifyOptions {
                algorithm,
                on_progress: Some(sink),
                cancel: Some(cancel),
            },
        );
        let raw = Box::into_raw(Box::new(result));
        let posted =
            unsafe { PostMessageW(hwnd_value as HWND, WM_APP_VERIFY_DONE, 0, raw as isize) };
        if posted == 0 {
            unsafe {
                drop(Box::from_raw(raw));
            }
        }
    });
}

fn percent(done: usize, total: usize) -> usize {
    (done * 100).checked_div(total).unwrap_or(0)
}

fn update_progress_label(ui: &mut Ui) {
    if !ui.busy {
        return;
    }
    let total = ui.entries.len();
    let completed = ui.progress_posted.min(total);
    let percent = percent(completed, total);

    update_counts(ui, completed);

    if let Some(started) = ui.started {
        let elapsed = started.elapsed();
        set_text(ui.lbl_time, &time_text(elapsed, 1));

        let mut text = String::from("Verifying ");
        push_usize(&mut text, completed);
        text.push('/');
        push_usize(&mut text, total);
        text.push_str(" (");
        push_usize(&mut text, percent);
        text.push_str("%) - ");
        push_millis(&mut text, elapsed.as_millis() as u64, 1);
        text.push_str("s elapsed");
        set_text(ui.lbl_status, &text);

        let mut title = String::from("RSFV - Verifying ");
        push_usize(&mut title, percent);
        title.push('%');
        set_text(ui.hwnd, &title);
    }
}

fn create_dialog(ui: &mut Ui) {
    if ui.busy {
        return;
    }

    let Some(files) = pick_files(ui.hwnd) else {
        return;
    };
    if files.is_empty() {
        return;
    }
    let Some(output) = pick_save_file(ui.hwnd) else {
        return;
    };

    let algorithm = sfv::detect_algorithm(&output);
    let count = files.len();
    let hwnd_value = ui.hwnd as isize;
    ui.busy = true;
    set_text(ui.lbl_status, "Creating checksum file...");

    std::thread::spawn(move || {
        let payload: Result<(PathBuf, usize), String> =
            sfv::create_checksum_file(&files, &output, algorithm)
                .map(|_| (output, count))
                .map_err(|error| io_error_text(&error));
        let raw = Box::into_raw(Box::new(payload));
        let posted =
            unsafe { PostMessageW(hwnd_value as HWND, WM_APP_CREATE_DONE, 0, raw as isize) };
        if posted == 0 {
            unsafe {
                drop(Box::from_raw(raw));
            }
        }
    });
}

fn pick_checksum_file(owner: HWND) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 32768];
    let filter: Vec<u16> = "Checksum files\0*.sfv;*.md5;*.crc\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = to_wide("Open checksum file");

    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = owner;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = buffer.as_mut_ptr();
    dialog.nMaxFile = buffer.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER | OFN_NOCHANGEDIR;

    if unsafe { GetOpenFileNameW(&mut dialog) } != 0 {
        Some(path_from_wide(&buffer))
    } else {
        None
    }
}

fn pick_files(owner: HWND) -> Option<Vec<PathBuf>> {
    let mut buffer = vec![0u16; 65536];
    let filter: Vec<u16> = "All files\0*.*\0\0".encode_utf16().collect();
    let title = to_wide("Select files to checksum");

    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = owner;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = buffer.as_mut_ptr();
    dialog.nMaxFile = buffer.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.Flags = OFN_ALLOWMULTISELECT
        | OFN_EXPLORER
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_NOCHANGEDIR;

    if unsafe { GetOpenFileNameW(&mut dialog) } != 0 {
        Some(parse_multi_paths(&buffer))
    } else {
        None
    }
}

fn pick_save_file(owner: HWND) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 1024];
    let default_name = to_wide("checksums.sfv");
    buffer[..default_name.len()].copy_from_slice(&default_name);

    let filter: Vec<u16> = "SFV (CRC32)\0*.sfv\0MD5\0*.md5\0All files\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = to_wide("Create checksum file");

    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = owner;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = buffer.as_mut_ptr();
    dialog.nMaxFile = buffer.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.nFilterIndex = 1;
    dialog.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_EXPLORER | OFN_NOCHANGEDIR;

    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        return None;
    }

    let mut path = path_from_wide(&buffer);
    let needs_extension = match path.extension() {
        Some(extension) => extension.is_empty(),
        None => true,
    };
    if needs_extension {
        let extension = if dialog.nFilterIndex == 2 {
            "md5"
        } else {
            "sfv"
        };
        path.set_extension(extension);
    }
    Some(path)
}

fn parse_multi_paths(buffer: &[u16]) -> Vec<PathBuf> {
    let mut parts: Vec<&[u16]> = Vec::new();
    let mut start = 0;
    let mut index = 0;

    while index < buffer.len() {
        if buffer[index] == 0 {
            if index == start {
                break;
            }
            parts.push(&buffer[start..index]);
            start = index + 1;
        }
        index += 1;
    }

    if parts.is_empty() {
        return Vec::new();
    }
    if parts.len() == 1 {
        return vec![PathBuf::from(OsString::from_wide(parts[0]))];
    }

    let directory = PathBuf::from(OsString::from_wide(parts[0]));
    parts[1..]
        .iter()
        .map(|part| directory.join(OsString::from_wide(part)))
        .collect()
}

fn path_from_wide(buffer: &[u16]) -> PathBuf {
    let length = buffer
        .iter()
        .position(|&value| value == 0)
        .unwrap_or(buffer.len());
    PathBuf::from(OsString::from_wide(&buffer[..length]))
}

fn counts(ui: &Ui) -> (usize, usize, usize) {
    let mut ok = 0;
    let mut bad = 0;
    let mut missing = 0;

    for entry in &ui.entries {
        match &entry.status {
            RowStatus::Ok => ok += 1,
            RowStatus::Mismatch => bad += 1,
            RowStatus::Missing => missing += 1,
            _ => {}
        }
    }

    (ok, bad, missing)
}

fn update_counts(ui: &Ui, completed: usize) {
    let total = ui.entries.len();
    let (ok, bad, missing) = counts(ui);

    let mut completed_text = String::from("Completed Files: ");
    push_usize(&mut completed_text, completed);
    completed_text.push('/');
    push_usize(&mut completed_text, total);
    completed_text.push_str(" (");
    push_usize(&mut completed_text, percent(completed, total));
    completed_text.push_str("%)");
    set_text(ui.lbl_completed, &completed_text);

    let mut bad_text = String::from("Bad: ");
    push_usize(&mut bad_text, bad);
    set_text(ui.lbl_bad, &bad_text);

    let mut missing_text = String::from("Missing: ");
    push_usize(&mut missing_text, missing);
    set_text(ui.lbl_missing, &missing_text);

    let mut ok_text = String::from("OK: ");
    push_usize(&mut ok_text, ok);
    set_text(ui.lbl_ok, &ok_text);
}

fn status_text(status: &RowStatus) -> String {
    match status {
        RowStatus::Pending => String::from("-"),
        RowStatus::Ok => String::from("OK"),
        RowStatus::Mismatch => String::from("FAILED. Checksum mismatch"),
        RowStatus::Missing => String::from("FAILED. File does not exist"),
        RowStatus::Error(error) => {
            let mut text = String::from("ERROR: ");
            text.push_str(error);
            text
        }
    }
}

fn time_text(elapsed: std::time::Duration, decimals: usize) -> String {
    let mut text = String::from("Time: ");
    push_millis(&mut text, elapsed.as_millis() as u64, decimals);
    text.push('s');
    text
}

fn set_text(hwnd: HWND, text: &str) {
    let text = to_wide(text);
    unsafe {
        SetWindowTextW(hwnd, text.as_ptr());
    }
}

struct DialogState {
    parent: HWND,
    title: Vec<u16>,
    body: Vec<u16>,
    meta: Vec<u16>,
    link: Vec<u16>,
    show_icon: bool,
}

fn show_about(ui: &Ui) {
    let body = "A fast, native checksum verifier for Windows.\nVerifies SFV, CRC32, and MD5 checksum files.";
    let meta = "Native Win32. Dark by default. Small on purpose.";
    let link = "https://github.com/stotena/rsfv";
    show_dark_dialog(ui, "About RSFV", body, meta, link, true);
}

fn show_dark_message(ui: &Ui, title: &str, body: &str) {
    show_dark_dialog(ui, title, body, "", "", false);
}

fn show_dark_dialog(ui: &Ui, title: &str, body: &str, meta: &str, link: &str, show_icon: bool) {
    unsafe {
        let state = Box::new(DialogState {
            parent: ui.hwnd,
            title: to_wide(title),
            body: to_wide(body),
            meta: to_wide(meta),
            link: to_wide(link),
            show_icon,
        });
        let state = Box::into_raw(state);

        let class_name = to_wide("RSFVAbout");
        let window_title = to_wide(title);
        let width = dpi_scale(560, ui.dpi);
        let height = if show_icon {
            dpi_scale(300, ui.dpi)
        } else {
            dpi_scale(220, ui.dpi)
        };
        let mut rect: RECT = std::mem::zeroed();
        GetWindowRect(ui.hwnd, &mut rect);
        let x = rect.left + ((rect.right - rect.left) - width) / 2;
        let y = rect.top + ((rect.bottom - rect.top) - height) / 2;

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            x,
            y,
            width,
            height,
            ui.hwnd,
            null_mut(),
            GetModuleHandleW(null()),
            state as *const c_void,
        );

        if hwnd.is_null() {
            drop(Box::from_raw(state));
            return;
        }

        let dark = 1i32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );

        EnableWindow(ui.hwnd, 0);
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
    }
}

fn register_about_class(hinstance: HINSTANCE, brush: HBRUSH, cursor: *mut c_void, icon: HICON) {
    let class_name = to_wide("RSFVAbout");
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(about_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: icon,
        hCursor: cursor,
        hbrBackground: brush,
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: icon,
    };
    unsafe {
        RegisterClassExW(&class);
    }
}

unsafe extern "system" fn about_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let create = lparam as *const CREATESTRUCTW;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*create).lpCreateParams as isize);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut paint);

            if !state_ptr.is_null() {
                let state = &*state_ptr;
                let ui_ptr = GetWindowLongPtrW(state.parent, GWLP_USERDATA) as *const Ui;
                if !ui_ptr.is_null() {
                    let ui = &*ui_ptr;
                    let mut client: RECT = std::mem::zeroed();
                    GetClientRect(hwnd, &mut client);
                    FillRect(hdc, &client, ui.brush_bg);

                    let pad = dpi_scale(28, ui.dpi);
                    let mut text_left = pad;
                    let mut top = dpi_scale(28, ui.dpi);

                    let old_font = SelectObject(hdc, ui.font);
                    SetBkMode(hdc, TRANSPARENT as i32);

                    if state.show_icon {
                        DrawIcon(hdc, pad, top, ui.icon_big);
                        let icon_size = dpi_scale(32, ui.dpi);
                        text_left = pad + icon_size + dpi_scale(16, ui.dpi);

                        let mut title_rect = RECT {
                            left: text_left,
                            top: top - dpi_scale(2, ui.dpi),
                            right: client.right - pad,
                            bottom: top + dpi_scale(22, ui.dpi),
                        };
                        SetTextColor(hdc, colorref(TEXT));
                        let title = to_wide("RSFV");
                        DrawTextW(
                            hdc,
                            title.as_ptr(),
                            -1,
                            &mut title_rect,
                            DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                        );

                        let mut version_rect = RECT {
                            left: text_left,
                            top: title_rect.bottom + dpi_scale(2, ui.dpi),
                            right: client.right - pad,
                            bottom: title_rect.bottom + dpi_scale(24, ui.dpi),
                        };
                        SetTextColor(hdc, colorref(TEXT_DIM));
                        let version = to_wide(concat!("Version ", env!("CARGO_PKG_VERSION")));
                        DrawTextW(
                            hdc,
                            version.as_ptr(),
                            -1,
                            &mut version_rect,
                            DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                        );

                        top += icon_size + dpi_scale(22, ui.dpi);
                        text_left = pad;
                    } else {
                        let mut title_rect = RECT {
                            left: pad,
                            top,
                            right: client.right - pad,
                            bottom: top + dpi_scale(24, ui.dpi),
                        };
                        SetTextColor(hdc, colorref(TEXT));
                        DrawTextW(
                            hdc,
                            state.title.as_ptr(),
                            -1,
                            &mut title_rect,
                            DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                        );
                        top += dpi_scale(34, ui.dpi);
                    }

                    let mut body_rect = RECT {
                        left: text_left,
                        top,
                        right: client.right - pad,
                        bottom: top + dpi_scale(64, ui.dpi),
                    };
                    SetTextColor(hdc, colorref(TEXT));
                    DrawTextW(
                        hdc,
                        state.body.as_ptr(),
                        -1,
                        &mut body_rect,
                        DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
                    );

                    if state.meta.len() > 1 {
                        let mut meta_rect = RECT {
                            left: pad,
                            top: body_rect.bottom + dpi_scale(14, ui.dpi),
                            right: client.right - pad,
                            bottom: body_rect.bottom + dpi_scale(38, ui.dpi),
                        };
                        SetTextColor(hdc, colorref(TEXT_DIM));
                        DrawTextW(
                            hdc,
                            state.meta.as_ptr(),
                            -1,
                            &mut meta_rect,
                            DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }

                    if state.link.len() > 1 {
                        let mut link_rect = RECT {
                            left: pad,
                            top: client.bottom - dpi_scale(40, ui.dpi),
                            right: client.right - pad,
                            bottom: client.bottom - dpi_scale(18, ui.dpi),
                        };
                        SetTextColor(hdc, colorref(ACCENT));
                        DrawTextW(
                            hdc,
                            state.link.as_ptr(),
                            -1,
                            &mut link_rect,
                            DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }

                    SelectObject(hdc, old_font);
                }
            }

            EndPaint(hwnd, &paint);
            0
        }
        WM_LBUTTONUP => {
            DestroyWindow(hwnd);
            0
        }
        WM_KEYDOWN => {
            let key = wparam as u16;
            if key == VK_ESCAPE || key == VK_RETURN {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;
            if !state_ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let state = Box::from_raw(state_ptr);
                EnableWindow(state.parent, 1);
                SetForegroundWindow(state.parent);
                SetFocus(state.parent);
            }
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_os(value: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().chain(std::iter::once(0)).collect()
}

fn load_icon(size: i32) -> HICON {
    unsafe {
        LoadImageW(
            GetModuleHandleW(null()),
            std::ptr::without_provenance(1),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        ) as HICON
    }
}

#[cfg(test)]
mod tests {
    use super::parse_multi_paths;
    use std::path::PathBuf;

    #[test]
    fn parses_single_selected_file() {
        let buffer: Vec<u16> = "C:\\dir\\file.txt\0\0".encode_utf16().collect();
        assert_eq!(
            parse_multi_paths(&buffer),
            vec![PathBuf::from("C:\\dir\\file.txt")]
        );
    }

    #[test]
    fn parses_multiple_selected_files() {
        let buffer: Vec<u16> = "C:\\dir\0a.txt\0b.txt\0\0".encode_utf16().collect();
        assert_eq!(
            parse_multi_paths(&buffer),
            vec![
                PathBuf::from("C:\\dir\\a.txt"),
                PathBuf::from("C:\\dir\\b.txt"),
            ]
        );
    }
}
