//! The Settings window: a Windows dialog made from [`crate::options`].

use super::*;
use crate::dialog::{self, Frame};
use crate::options::{self, FIELDS, Kind, PAGES, Page, layout};
use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;

const TITLE: &str = "mittens settings";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const SHORTCUT_COLUMN: u32 = 90;

static DIALOG: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static FORM: RefCell<Option<Form>> = const { RefCell::new(None) };
}

struct Contents {
    shown: Vec<String>,
    shortcuts: Vec<String>,
    path: String,
}

struct Form {
    shown: Vec<String>,
    choices: Vec<Vec<(String, String)>>,
}

pub(super) fn window() -> HWND {
    DIALOG.load(SeqCst) as HWND
}

/// True when the message was for the Settings window, which has then dealt with it.
pub(super) fn takes(msg: &MSG) -> bool {
    let dialog = window();
    !dialog.is_null() && unsafe { IsDialogMessageW(dialog, msg) } != 0
}

pub(super) fn open(owner: HWND) {
    if !window().is_null() {
        unsafe { SetForegroundWindow(window()) };
        return;
    }
    let Some(contents) = with_app(|a| a.settings_contents()) else {
        return;
    };
    let controls: Vec<dialog::Control> = layout::controls(VERSION)
        .into_iter()
        .map(|placed| placed.control)
        .collect();
    let frame = Frame {
        title: TITLE,
        style: WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_MODALFRAME | DS_CENTER) as u32,
        width: layout::WIDTH,
        height: layout::HEIGHT,
        font: "Segoe UI",
        point_size: 9,
    };
    let template = dialog::template(&frame, &controls);
    let dialog = unsafe {
        // With the manifest, loading this gives the controls their current look. It is loaded
        // here so a start without the Settings window does not pay for it.
        LoadLibraryW(wide("comctl32.dll").as_ptr());
        CreateDialogIndirectParamW(
            GetModuleHandleW(null()),
            template.as_ptr().cast(),
            owner,
            Some(procedure),
            0,
        )
    };
    if dialog.is_null() {
        with_app(|a| a.notify_for("Windows could not open the Settings window", 5000));
        return;
    }
    let form = Form::new(contents.shown);
    form.fill(dialog, &contents.shortcuts, &contents.path);
    FORM.with(|f| *f.borrow_mut() = Some(form));
    DIALOG.store(dialog as isize, SeqCst);
    unsafe { ShowWindow(dialog, SW_SHOW) };
}

unsafe extern "system" fn procedure(
    dialog: HWND,
    message: u32,
    wparam: WPARAM,
    _lparam: LPARAM,
) -> isize {
    match message {
        WM_INITDIALOG => 1,
        WM_COMMAND => {
            command(dialog, wparam as u16, (wparam >> 16) as u16 as u32);
            1
        }
        WM_CLOSE => {
            unsafe { DestroyWindow(dialog) };
            1
        }
        WM_DESTROY => {
            DIALOG.store(0, SeqCst);
            FORM.with(|f| {
                if let Ok(mut form) = f.try_borrow_mut() {
                    *form = None;
                }
            });
            0
        }
        _ => 0,
    }
}

fn command(dialog: HWND, id: u16, notification: u32) {
    match id {
        layout::PAGE_LIST if notification == LBN_SELCHANGE => {
            let at = send(dialog, id, LB_GETCURSEL, 0, 0);
            if let Some(&(page, _)) = PAGES.get(at as usize) {
                show_page(dialog, page);
            }
        }
        layout::SAVE => {
            if apply(dialog) {
                unsafe { DestroyWindow(dialog) };
            }
        }
        layout::APPLY => {
            apply(dialog);
        }
        layout::CANCEL => unsafe {
            DestroyWindow(dialog);
        },
        layout::OPEN_FILE => {
            with_app(|a| a.open_config());
        }
        layout::OPEN_FOLDER => open_folder(dialog),
        _ => {}
    }
}

fn send(dialog: HWND, id: u16, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { SendDlgItemMessageW(dialog, i32::from(id), message, wparam, lparam) }
}

fn add(dialog: HWND, id: u16, message: u32, text: &str) {
    send(dialog, id, message, 0, wide(text).as_ptr() as LPARAM);
}

fn set_text(dialog: HWND, id: u16, text: &str) {
    unsafe { SetDlgItemTextW(dialog, i32::from(id), wide(text).as_ptr()) };
}

fn text_of(dialog: HWND, id: u16) -> String {
    let mut buffer = [0u16; 512];
    let length = unsafe {
        GetDlgItemTextW(
            dialog,
            i32::from(id),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    String::from_utf16_lossy(&buffer[..length as usize])
}

fn set_checked(dialog: HWND, id: u16, on: bool) {
    send(dialog, id, BM_SETCHECK, usize::from(on), 0);
}

fn is_checked(dialog: HWND, id: u16) -> bool {
    send(dialog, id, BM_GETCHECK, 0, 0) == 1
}

fn show_page(dialog: HWND, page: Page) {
    for placed in layout::controls(VERSION) {
        let Some(own) = placed.page else {
            continue;
        };
        unsafe {
            let control = GetDlgItem(dialog, i32::from(placed.control.id));
            ShowWindow(control, if own == page { SW_SHOW } else { SW_HIDE });
        }
    }
}

fn go_to(dialog: HWND, field: usize) {
    let page = FIELDS[field].page;
    if let Some(at) = PAGES.iter().position(|&(p, _)| p == page) {
        send(dialog, layout::PAGE_LIST, LB_SETCURSEL, at, 0);
    }
    show_page(dialog, page);
    unsafe {
        let control = GetDlgItem(dialog, i32::from(layout::field_id(field, 0)));
        SendMessageW(dialog, WM_NEXTDLGCTL, control as WPARAM, 1);
    }
}

fn say(dialog: HWND, text: &str) {
    let (text, title) = (wide(text), wide(TITLE));
    unsafe {
        MessageBoxW(
            dialog,
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONWARNING,
        )
    };
}

/// Writes what was changed. False when something can't be written; the window then says why.
fn apply(dialog: HWND) -> bool {
    let read = FORM.with(|f| {
        let form = f.borrow();
        let form = form.as_ref()?;
        let held = form.held(dialog);
        let changes = options::changes(&form.shown, &held);
        Some((held, changes))
    });
    let Some((held, changes)) = read else {
        return false;
    };
    let changes = match changes {
        Ok(changes) => changes,
        Err((field, why)) => {
            go_to(dialog, field);
            say(dialog, &why);
            return false;
        }
    };
    if changes.is_empty() {
        return true;
    }
    match with_app(|a| a.save_from_settings(&changes)) {
        Some(Ok(())) => {
            FORM.with(|f| {
                if let Some(form) = f.borrow_mut().as_mut() {
                    form.shown = held;
                }
            });
            true
        }
        Some(Err(why)) => {
            say(dialog, &why);
            false
        }
        None => false,
    }
}

fn open_folder(dialog: HWND) {
    let Some(Some(file)) = with_app(|a| a.config_file()) else {
        return;
    };
    let Some(folder) = file.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(folder);
    let (open, folder) = (wide("open"), wide(&folder.to_string_lossy()));
    unsafe {
        ShellExecuteW(
            dialog,
            open.as_ptr(),
            folder.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
}

fn fixed_width_fonts() -> Vec<String> {
    unsafe extern "system" fn found(
        font: *const LOGFONTW,
        _metrics: *const TEXTMETRICW,
        _kind: u32,
        list: LPARAM,
    ) -> i32 {
        // SAFETY: GDI passes a valid font, and `list` is the vector of the caller below.
        let (font, list) = unsafe { (&*font, &mut *(list as *mut Vec<String>)) };
        let name = &font.lfFaceName;
        let end = name.iter().position(|&u| u == 0).unwrap_or(name.len());
        let name = String::from_utf16_lossy(&name[..end]);
        // Names starting with "@" are the sideways forms of Asian fonts.
        if font.lfPitchAndFamily & 3 == FIXED_PITCH && !name.starts_with('@') {
            list.push(name);
        }
        1
    }
    let mut list: Vec<String> = Vec::new();
    unsafe {
        let screen = GetDC(null_mut());
        let mut any: LOGFONTW = std::mem::zeroed();
        any.lfCharSet = DEFAULT_CHARSET;
        EnumFontFamiliesExW(
            screen,
            &any,
            Some(found),
            &mut list as *mut Vec<String> as LPARAM,
            0,
        );
        ReleaseDC(null_mut(), screen);
    }
    list.sort_by_key(|name| name.to_lowercase());
    list.dedup();
    list
}

impl Form {
    fn new(shown: Vec<String>) -> Form {
        let choices = FIELDS
            .iter()
            .zip(&shown)
            .map(|(field, current)| match field.kind {
                Kind::Fonts => fixed_width_fonts()
                    .into_iter()
                    .map(|name| (name.clone(), name))
                    .collect(),
                _ => field.choices(current),
            })
            .collect();
        Form { shown, choices }
    }

    fn fill(&self, dialog: HWND, shortcuts: &[String], path: &str) {
        for (_, name) in PAGES {
            add(dialog, layout::PAGE_LIST, LB_ADDSTRING, name);
        }
        send(dialog, layout::PAGE_LIST, LB_SETCURSEL, 0, 0);
        let column = &SHORTCUT_COLUMN as *const u32 as LPARAM;
        send(dialog, layout::KEY_LIST, LB_SETTABSTOPS, 1, column);
        for line in shortcuts {
            add(dialog, layout::KEY_LIST, LB_ADDSTRING, line);
        }
        set_text(dialog, layout::CONFIG_PATH, path);

        for (i, field) in FIELDS.iter().enumerate() {
            let (current, choices) = (&self.shown[i], &self.choices[i]);
            let id = layout::field_id(i, 0);
            match field.kind {
                Kind::Check => set_checked(dialog, id, current == "true"),
                Kind::Radio(_) => {
                    for (n, (_, value)) in choices.iter().enumerate() {
                        set_checked(dialog, layout::field_id(i, n), value == current);
                    }
                }
                Kind::List(_) | Kind::Themes => {
                    for (label, _) in choices {
                        add(dialog, id, CB_ADDSTRING, label);
                    }
                    if let Some(at) = choices.iter().position(|(_, v)| v == current) {
                        send(dialog, id, CB_SETCURSEL, at, 0);
                    }
                }
                Kind::Open(_) | Kind::Fonts => {
                    for (label, _) in choices {
                        add(dialog, id, CB_ADDSTRING, label);
                    }
                    set_text(dialog, id, current);
                }
                Kind::Line => set_text(dialog, id, current),
            }
        }
    }

    /// What every control holds now, in the order of [`FIELDS`].
    fn held(&self, dialog: HWND) -> Vec<String> {
        FIELDS
            .iter()
            .enumerate()
            .map(|(i, field)| {
                let (shown, choices) = (&self.shown[i], &self.choices[i]);
                let id = layout::field_id(i, 0);
                let picked = match field.kind {
                    Kind::Check => return is_checked(dialog, id).to_string(),
                    Kind::Open(_) | Kind::Fonts | Kind::Line => return text_of(dialog, id),
                    Kind::Radio(_) => {
                        (0..choices.len()).find(|&n| is_checked(dialog, layout::field_id(i, n)))
                    }
                    Kind::List(_) | Kind::Themes => {
                        usize::try_from(send(dialog, id, CB_GETCURSEL, 0, 0)).ok()
                    }
                };
                picked
                    .and_then(|n| choices.get(n))
                    .map_or_else(|| shown.clone(), |(_, value)| value.clone())
            })
            .collect()
    }
}

impl App {
    fn settings_contents(&mut self) -> Contents {
        self.reload_check();
        Contents {
            shown: options::read(&self.cfg),
            shortcuts: options::shortcuts(&self.keymap),
            path: self
                .config_file()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
        }
    }

    fn save_from_settings(&mut self, changes: &[(&str, String)]) -> Result<(), String> {
        let path = self
            .config_file()
            .ok_or("there is no place for the config file")?;
        let changes: Vec<(&str, &str)> = changes.iter().map(|(k, v)| (*k, v.as_str())).collect();
        config::save_keys(&path, &changes)?;
        if changes.iter().any(|(key, _)| *key == "tab_bar") {
            self.bar_override = None;
        }
        self.reload_config(true);
        Ok(())
    }
}
