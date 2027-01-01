//! Keyboard input and the commands it runs.

use super::*;

fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

pub(super) fn current_mods() -> Mods {
    Mods {
        shift: key_down(VK_SHIFT),
        alt: key_down(VK_MENU),
        ctrl: key_down(VK_CONTROL),
    }
}

fn scancode_of(lparam: isize) -> u16 {
    ((lparam >> 16) & 0xff) as u16
}

fn physical_key(lparam: isize) -> usize {
    ((lparam >> 16) & 0x1ff) as usize
}

fn unshifted(vk: VIRTUAL_KEY) -> Option<char> {
    let c = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_CHAR) } & 0x7fff_ffff;
    let c = char::from_u32(c).filter(|c| !c.is_control())?;
    c.to_lowercase().next()
}

fn typed(vk: VIRTUAL_KEY, scancode: u16, state: &[u8; 256]) -> String {
    let mut buf = [0u16; 8];
    let n = unsafe {
        ToUnicodeEx(
            vk as u32,
            scancode as u32,
            state.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as i32,
            4,
            GetKeyboardLayout(0),
        )
    };
    if n > 0 {
        String::from_utf16_lossy(&buf[..n as usize])
    } else {
        String::new()
    }
}

fn kitty_bytes(
    vk: VIRTUAL_KEY,
    lparam: isize,
    mut mods: Mods,
    alt_gr: bool,
    kind: Kind,
    enh: Enhancements,
) -> Option<Vec<u8>> {
    let scancode = scancode_of(lparam);
    let extended = (lparam >> 24) & 1 != 0;
    let mut state = [0u8; 256];
    unsafe { GetKeyboardState(state.as_mut_ptr()) };
    let mut shifted = None;
    let code = match kitty_keys::code_from_vk(vk, scancode, extended) {
        Some(code) => code,
        None => {
            let c = unshifted(vk)?;
            if alt_gr {
                if !enh.all_keys() {
                    return None;
                }
                mods.ctrl = false;
                mods.alt = false;
            }
            if enh.alternates() && mods.shift {
                let mut with_shift = [0u8; 256];
                with_shift[VK_SHIFT as usize] = 0x80;
                shifted = typed(vk, scancode, &with_shift).chars().next();
            }
            Code::Char(c)
        }
    };
    let types_text = matches!(code, Code::Char(_) | Code::Keypad(_));
    let text = if enh.text() && enh.all_keys() && types_text && !(mods.ctrl || mods.alt) {
        typed(vk, scancode, &state)
    } else {
        String::new()
    };
    let event = Event {
        code,
        mods,
        kind,
        shifted,
        base: kitty_keys::us_key(scancode).filter(|_| enh.alternates()),
        text: &text,
    };
    kitty_keys::encode(enh, &event)
}

pub(super) fn combo_for(vk: VIRTUAL_KEY, mods: Mods) -> Option<Combo> {
    let ch = |c: char| KeyId::Char(c);
    let key = match vk {
        0x30..=0x39 | 0x41..=0x5A => ch((vk as u8 as char).to_ascii_lowercase()),
        VK_OEM_PLUS => ch('='),
        VK_OEM_MINUS => ch('-'),
        VK_OEM_COMMA => ch(','),
        VK_OEM_PERIOD => ch('.'),
        VK_OEM_1 => ch(';'),
        VK_OEM_2 => ch('/'),
        VK_OEM_3 => ch('`'),
        VK_OEM_4 => ch('['),
        VK_OEM_5 => ch('\\'),
        VK_OEM_6 => ch(']'),
        VK_OEM_7 => ch('\''),
        VK_ADD => KeyId::Add,
        VK_SUBTRACT => KeyId::Subtract,
        VK_NUMPAD0 => KeyId::Num0,
        VK_RETURN => KeyId::Enter,
        VK_TAB => KeyId::Tab,
        VK_SPACE => KeyId::Space,
        VK_BACK => KeyId::Backspace,
        VK_ESCAPE => KeyId::Escape,
        VK_LEFT => KeyId::Left,
        VK_RIGHT => KeyId::Right,
        VK_UP => KeyId::Up,
        VK_DOWN => KeyId::Down,
        VK_HOME => KeyId::Home,
        VK_END => KeyId::End,
        VK_PRIOR => KeyId::PageUp,
        VK_NEXT => KeyId::PageDown,
        VK_INSERT => KeyId::Insert,
        VK_DELETE => KeyId::Delete,
        f if (VK_F1..=VK_F24).contains(&f) => KeyId::F((f - VK_F1 + 1) as u8),
        _ => return None,
    };
    Some(Combo::new(mods.ctrl, mods.alt, mods.shift, key))
}

fn search_swallows(vk: VIRTUAL_KEY) -> bool {
    matches!(
        vk,
        VK_UP
            | VK_DOWN
            | VK_LEFT
            | VK_RIGHT
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
            | VK_TAB
    ) || (VK_F1..=VK_F24).contains(&vk)
}

impl App {
    pub(super) fn answering_input(&self) -> bool {
        self.typed_at.is_some_and(|t| t.elapsed() < INPUT_WINDOW)
    }

    fn note_typing(&mut self) {
        self.typed_at = Some(Instant::now());
        if self.bench && self.shared.key_us.load(SeqCst) == 0 {
            self.shared.reply_us.store(0, SeqCst);
            self.reply_parsed = false;
            self.shared.key_us.store(self.shared.now_us(), SeqCst);
        }
    }

    pub(super) fn send_input(&mut self, bytes: &[u8]) {
        let tab = &mut self.session.tabs[self.session.current];
        let pane = tab.active_pane_mut();
        let scrolled = pane.terminal.term.grid().display_offset() != 0;
        if scrolled {
            pane.terminal.scroll_to_bottom();
        }
        let selected = select::clear(&mut pane.terminal.term);
        if let Some(pty) = &mut pane.pty {
            pty.write(bytes);
        }
        if scrolled || selected {
            self.redraw_now();
        }
        self.note_typing();
        self.shared.log("key  ->", bytes);
    }

    pub(super) fn handle_actions(&mut self, actions: Vec<(PaneId, Action)>) {
        let mut titles = false;
        for (id, action) in actions {
            match action {
                Action::Reply(bytes) => {
                    self.shared.log("reply->", &bytes);
                    if let Some(p) = find_pane(&mut self.session.tabs, id)
                        && let Some(pty) = &mut p.pty
                    {
                        pty.write(&bytes);
                    }
                }
                Action::Title(t) => {
                    if let Some(p) = find_pane(&mut self.session.tabs, id) {
                        p.title = Some(t);
                    }
                    titles = true;
                }
                Action::ResetTitle => {
                    if let Some(p) = find_pane(&mut self.session.tabs, id) {
                        p.title = None;
                    }
                    titles = true;
                }
                Action::Cwd(folder) => {
                    if let Some(p) = find_pane(&mut self.session.tabs, id) {
                        p.place.reported = Some(folder);
                    }
                    self.place_soon();
                }
                Action::Bell => {
                    self.ring_bell();
                    let visual = matches!(
                        self.cfg.terminal.bell,
                        crate::config::BellMode::Flash | crate::config::BellMode::Both
                    );
                    if visual && self.session.alert(id) {
                        self.layers.dirty = true;
                    }
                }
                Action::ClipboardStore(text) => {
                    set_clipboard_text(self.hwnd, &text);
                }
                Action::ClipboardLoad(reply) => {
                    let text = clipboard_text(self.hwnd).unwrap_or_default();
                    if let Some(p) = find_pane(&mut self.session.tabs, id)
                        && let Some(pty) = &mut p.pty
                    {
                        pty.write(&reply.bytes(&text));
                    }
                }
            }
        }
        if titles {
            self.layers.dirty = true;
            self.update_window_title();
        }
    }

    pub(super) fn run_command(&mut self, cmd: Command) -> bool {
        match cmd {
            Command::NewTab => self.new_tab(),
            Command::ClosePane => {
                let (tab, id) = (self.session.current, self.tab().active);
                if self.close_pane(tab, id) {
                    self.request_close();
                }
            }
            Command::CloseTab => {
                if self.remove_tab(self.session.current) {
                    self.request_close();
                }
            }
            Command::SplitRight => self.split(Some(Axis::Columns)),
            Command::SplitDown => self.split(Some(Axis::Rows)),
            Command::SplitAuto => self.split(None),
            Command::Focus(dir) => {
                if let Some(id) = self.session.neighbor_pane(dir, self.area()) {
                    self.focus(id);
                }
            }
            Command::NextPane | Command::PrevPane => {
                let id = self.session.cycle_pane(cmd == Command::NextPane);
                self.focus(id);
            }
            Command::Resize(dir) => {
                if self.session.resize(self.area(), dir) {
                    self.relayout();
                }
            }
            Command::ToggleZoom => {
                self.session.toggle_zoom();
                self.relayout();
            }
            Command::NextTab => self.switch_tab(self.session.neighbor_tab(true)),
            Command::PrevTab => self.switch_tab(self.session.neighbor_tab(false)),
            Command::Tab(n) => self.switch_tab(self.session.tab_number(n)),
            Command::NewTabProfile(n) => self.new_tab_profile(n),
            Command::MoveTabLeft => self.move_tab(true),
            Command::MoveTabRight => self.move_tab(false),
            Command::Copy => {
                self.copy_selection();
            }
            Command::SelectAll => self.select_all(),
            Command::Paste => self.paste(),
            Command::FontBigger => self.zoom(self.renderer.fonts.font_size + 1.0),
            Command::FontSmaller => self.zoom(self.renderer.fonts.font_size - 1.0),
            Command::FontReset => self.zoom(self.base_font_size),
            Command::ScrollPageUp | Command::ScrollPageDown => {
                let pane = self.tab_mut().active_pane_mut();
                if pane.terminal.mode().contains(TermMode::ALT_SCREEN) {
                    return false;
                }
                pane.terminal.scroll_page(cmd == Command::ScrollPageUp);
                self.redraw_now();
            }
            Command::ScrollTop | Command::ScrollBottom => {
                let pane = self.tab_mut().active_pane_mut();
                if pane.terminal.mode().contains(TermMode::ALT_SCREEN) {
                    return false;
                }
                if cmd == Command::ScrollTop {
                    pane.terminal.scroll_to_top();
                } else {
                    pane.terminal.scroll_to_bottom();
                }
                self.redraw_now();
            }
            Command::Search => self.toggle_search(),
            Command::Hints => self.toggle_hints(),
            Command::ToggleTabBar => {
                self.bar_override = Some(!self.bar_for(self.session.tabs.len()));
                self.relayout();
            }
            Command::ToggleTitleBar => self.toggle_title_bar(),
            Command::SaveLayout => self.save_layout(),
            Command::Menu => unsafe {
                PostMessageW(self.hwnd, WM_APP_MENU, 0, 0);
            },
            Command::Settings => unsafe {
                PostMessageW(self.hwnd, WM_APP_SETTINGS, 0, 0);
            },
        }
        true
    }

    pub(super) fn paste(&mut self) {
        if let Some(text) = clipboard_text(self.hwnd) {
            if self.search.is_some() {
                return self.search_paste(&text);
            }
            let bracketed = self
                .active()
                .terminal
                .mode()
                .contains(TermMode::BRACKETED_PASTE);
            self.send_input(&keys::encode_paste(&text, bracketed));
        }
    }

    pub(super) fn on_keyup(&mut self, vk: VIRTUAL_KEY, lparam: isize) -> bool {
        if matches!(vk, VK_CONTROL | VK_SHIFT | VK_MENU) {
            self.update_link_hover();
        }
        let down = &mut self.kitty_down[physical_key(lparam)];
        if !std::mem::take(down) {
            return false;
        }
        let enh = Enhancements::from_mode(self.active().terminal.mode());
        if enh.events()
            && let Some(bytes) = kitty_bytes(vk, lparam, current_mods(), false, Kind::Release, enh)
        {
            self.send_input(&bytes);
        }
        true
    }

    pub(super) fn on_keydown(&mut self, vk: VIRTUAL_KEY, lparam: isize) -> bool {
        if matches!(vk, VK_CONTROL | VK_SHIFT | VK_MENU) {
            self.update_link_hover();
        }
        let mods = current_mods();
        let alt_gr = mods.ctrl && mods.alt && key_down(VK_RMENU);
        if self.hints_key(vk, mods, (lparam >> 30) & 1 != 0) {
            return true;
        }
        if self.search_key(vk, mods) {
            return true;
        }
        if !alt_gr
            && let Some(combo) = combo_for(vk, mods)
            && let Some(cmd) = self.keymap.get(combo)
            && self.run_command(cmd)
        {
            return true;
        }
        if mods.alt && vk == VK_F4 {
            return false;
        }
        if self.search.is_some() {
            return !mods.alt && search_swallows(vk);
        }
        let enh = Enhancements::from_mode(self.active().terminal.mode());
        if !enh.is_empty() {
            let kind = if (lparam >> 30) & 1 != 0 {
                Kind::Repeat
            } else {
                Kind::Press
            };
            if let Some(bytes) = kitty_bytes(vk, lparam, mods, alt_gr, kind, enh) {
                self.kitty_down[physical_key(lparam)] = true;
                self.send_input(&bytes);
                return true;
            }
        }

        let key = match vk {
            VK_UP => Key::Up,
            VK_DOWN => Key::Down,
            VK_LEFT => Key::Left,
            VK_RIGHT => Key::Right,
            VK_HOME => Key::Home,
            VK_END => Key::End,
            VK_PRIOR => Key::PageUp,
            VK_NEXT => Key::PageDown,
            VK_INSERT => Key::Insert,
            VK_DELETE => Key::Delete,
            VK_TAB => Key::Tab,
            VK_SPACE => Key::Space,
            f if (VK_F1..=VK_F12).contains(&f) => Key::F((f - VK_F1 + 1) as u8),
            _ => return false,
        };
        let app_cursor = self.active().terminal.mode().contains(TermMode::APP_CURSOR);
        match keys::encode_key(key, mods, app_cursor) {
            Some(bytes) => {
                self.send_input(&bytes);
                true
            }
            None => false,
        }
    }

    pub(super) fn on_char(&mut self, unit: u16, alt: bool) {
        if let Some(c) = self.joiner.push(unit) {
            if self.hints.is_some() {
                return;
            }
            if self.search.is_some() {
                if !alt {
                    self.search_char(c);
                }
                return;
            }
            self.send_input(&keys::encode_char(c, alt));
        }
    }
}
