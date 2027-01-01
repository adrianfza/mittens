//! Starting up: arguments, config, window, renderer, message loop.

use super::*;
use crate::win::registry;
use crate::{dropdown, explorer, layout_file};

pub(super) fn report(text: &str) {
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 || cfg!(debug_assertions) {
        println!("\n{text}");
    } else {
        let body = wide(text);
        let caption = wide("mittens");
        unsafe { MessageBoxW(null_mut(), body.as_ptr(), caption.as_ptr(), MB_OK) };
    }
}

fn under_wine() -> bool {
    unsafe {
        let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        !ntdll.is_null() && GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
    }
}

fn conpty_label() -> String {
    match portable_pty::win::sideloaded_conpty() {
        Some(dll) => {
            let version = std::fs::read_to_string(dll.with_file_name("VERSION.txt"))
                .map(|v| v.trim().to_string())
                .unwrap_or_default();
            if version.is_empty() {
                "ConPTY: newer one (sideloaded)".into()
            } else {
                format!("ConPTY {version}")
            }
        }
        None => "ConPTY: built into Windows (slower, see README)".into(),
    }
}

fn list_shells(cfg: &Config) -> String {
    let probe = Probe::from_system(cfg);
    let shells = probe.detect();
    if shells.is_empty() {
        return "No shells found.".into();
    }
    let mut out =
        String::from("Shells found on this PC (first one is used for shell = \"auto\"):\n");
    for s in shells {
        out += &format!("  {:<11} {:<20} {}\n", s.id, s.label, s.program.display());
    }
    out
}

fn init_config(args: &Args) -> (bool, String) {
    let Some(path) = args.config.clone().or_else(config::default_path) else {
        return (
            false,
            "mittens: can't tell where the config file goes".into(),
        );
    };
    match config::init(&path, args.shell.as_deref()) {
        Ok(true) => (true, format!("created {}", path.display())),
        Ok(false) => (true, format!("kept {} as it is", path.display())),
        Err(e) => (false, format!("mittens: {e}")),
    }
}

fn import_theme(args: &Args, source: &std::path::Path) -> (bool, String) {
    let Some(path) = args.config.clone().or_else(config::default_path) else {
        return (
            false,
            "mittens: can't tell where the config file goes".into(),
        );
    };
    match config::import::import_theme(source, &path) {
        Ok((name, file)) => (
            true,
            format!(
                "imported as {}\nuse it with: theme = \"{name}\"",
                file.display()
            ),
        ),
        Err(e) => (false, format!("mittens: {e}")),
    }
}

fn explorer_menu(add: bool) -> (bool, String) {
    let done = if add {
        std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| registry::add_menu(&exe.to_string_lossy()))
    } else {
        registry::remove_menu()
    };
    match done {
        Ok(()) if add => (
            true,
            format!(
                "added \"{}\" to the right-click menu of folders\n\
                 (on Windows 11 it is under \"Show more options\")",
                explorer::LABEL
            ),
        ),
        Ok(()) => (true, format!("removed \"{}\"", explorer::LABEL)),
        Err(e) => (false, format!("mittens: {e}")),
    }
}

pub fn run() {
    let start = Instant::now();
    let args: Args = match cli::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => return report(&e),
    };
    if args.help {
        return report(cli::HELP);
    }
    if args.version {
        return report(concat!("mittens ", env!("CARGO_PKG_VERSION")));
    }

    if let Some(source) = &args.import_theme {
        let (done, text) = import_theme(&args, source);
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 || cfg!(debug_assertions) {
            println!("{text}");
        } else {
            report(&text);
        }
        std::process::exit(if done { 0 } else { 1 });
    }

    if args.add_explorer_menu || args.remove_explorer_menu {
        let (done, text) = explorer_menu(args.add_explorer_menu);
        report(&text);
        std::process::exit(if done { 0 } else { 1 });
    }

    if args.init_config {
        let (done, text) = init_config(&args);
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 || cfg!(debug_assertions) {
            println!("{text}");
        }
        std::process::exit(if done { 0 } else { 1 });
    }

    let upgraded: Vec<String> = args
        .config
        .clone()
        .or_else(config::default_path)
        .map(|path| {
            [
                config::upgrade::old_cursor_default(&path),
                config::upgrade::old_right_click_default(&path),
            ]
            .into_iter()
            .flatten()
            .collect()
        })
        .unwrap_or_default();
    let (cfg, cfg_err) = config::load(args.config.as_deref());
    if args.list_shells {
        return report(&list_shells(&cfg));
    }
    let dropdown = args.dropdown && cfg.window.dropdown;
    if args.dropdown && args.hidden && !dropdown {
        return;
    }

    let renderer_choice = args.renderer.unwrap_or(cfg.render.renderer);
    let mut session = Session::new();
    let first_id = session.alloc_id();

    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let theme = Theme::from_config(&cfg.colors);
    let profile_themes = Theme::of_profiles(&cfg.profile_colors);
    let mut fonts = Fonts::new(
        &cfg.font.family,
        cfg.font.size,
        cfg.window.padding,
        unsafe { GetDpiForSystem() },
        (cfg.typography.line_height, cfg.typography.letter_spacing),
    );
    fonts.set_fallbacks(&cfg.font.fallback);
    fonts.set_color_emoji(cfg.font.color_emoji);
    fonts.set_beam(cfg.cursor.thickness);
    let (cols, rows) = (
        cfg.window.columns.max(2) as usize,
        cfg.window.rows.max(1) as usize,
    );

    let mut notes = String::new();
    for note in &upgraded {
        notes += &format!("\x1b[33mmittens: {note}\x1b[0m\r\n\r\n");
    }
    if let Some(e) = &cfg_err {
        notes +=
            &format!("\x1b[33mmittens: config problem, using defaults:\r\n  {e}\x1b[0m\r\n\r\n");
    }

    let shared = Arc::new(Shared {
        start,
        hwnd: AtomicIsize::new(0),
        pending: AtomicBool::new(false),
        first_output_us: AtomicU64::new(0),
        key_us: AtomicU64::new(0),
        reply_us: AtomicU64::new(0),
        gpu_done_us: AtomicU64::new(0),
        log: if args.log { Log::create() } else { None },
    });
    if let Some(log) = &shared.log {
        notes += &format!(
            "\x1b[2mmittens: logging to {}\x1b[0m\r\n",
            log.path.display()
        );
    }
    let folder = args.directory.as_deref().and_then(|given| {
        let folder = explorer::folder(given);
        if folder.is_none() {
            notes += &format!(
                "\x1b[33mmittens: there is no folder {}\x1b[0m\r\n\r\n",
                given.display()
            );
        }
        folder
    });
    let mut hotkey = None;
    let mut key_taken = false;
    if dropdown && let Ok(key) = dropdown::parse_hotkey(&cfg.window.dropdown_hotkey) {
        if quake::is_free(key) {
            hotkey = Some(key);
        } else {
            key_taken = true;
            notes += &format!(
                "\x1b[33mmittens: {}. This is a normal window.\x1b[0m\r\n\r\n",
                quake::taken(&cfg.window.dropdown_hotkey)
            );
        }
    }
    let (tx, rx) = mpsc::channel::<(PaneId, Vec<u8>)>();
    let probe = Probe::from_system(&cfg);
    let mut title = String::from("mittens");
    let mut conpty = String::new();
    let replay = match &args.replay {
        Some(path) => match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) => return report(&format!("mittens: can't read {}: {e}", path.display())),
        },
        None => None,
    };
    let asked_otherwise = args.no_startup_session
        || args.directory.is_some()
        || args.shell.is_some()
        || args.profile.is_some()
        || args.replay.is_some();
    let config_path = args.config.clone().or_else(config::default_path);
    let startup = layout_file::startup_file(
        &cfg.shell.startup_session,
        asked_otherwise,
        config_path.as_deref(),
    );
    let mut opening = match layout_file::opening(args.session.as_deref(), startup.as_deref()) {
        Ok(opening) => opening,
        Err(e) => return report(&format!("mittens: {e}")),
    };
    if let Some(note) = &opening.note {
        notes += &format!("\x1b[33mmittens: {note}\x1b[0m\r\n\r\n");
    }
    let mut startup_commands = std::mem::take(&mut opening.commands);
    startup_commands.extend(args.commands.iter().cloned());
    let mut spec = None;
    let mut label = String::from("replay");
    let pty = if replay.is_some() {
        title = String::from("mittens · replay");
        None
    } else {
        let resolved = probe
            .launch(&cfg, args.profile.as_deref(), args.shell.as_deref())
            .map(|(mut found, note)| {
                found.cwd = folder.clone().or(found.cwd);
                if let Some(note) = note {
                    notes += &format!(
                        "\x1b[33mmittens: {}\x1b[0m\r\n\r\n",
                        note.replace('\n', "\r\n")
                    );
                }
                found
            });
        match resolved {
            Ok(found) => {
                title = format!("mittens · {}", found.label);
                label = found.label.clone();
                let spawned = opening.layout.is_none().then(|| {
                    spawn_shell(
                        &found,
                        first_id,
                        (cols as u16, rows as u16),
                        tx.clone(),
                        &shared,
                    )
                });
                spec = Some(found);
                match spawned {
                    Some(Ok(p)) => {
                        conpty = conpty_label();
                        Some(p)
                    }
                    Some(Err(e)) => {
                        notes += &format!("\x1b[31mmittens: {e}\x1b[0m\r\n");
                        None
                    }
                    None => None,
                }
            }
            Err(e) => {
                notes += &format!("\x1b[31mmittens: {e}\x1b[0m\r\n\r\n");
                notes += &list_shells(&cfg).replace('\n', "\r\n");
                notes += "\r\nSet `shell` in your config or start with --shell <name>.\r\n";
                None
            }
        }
    };

    let frameless = hotkey.is_none() && cfg.window.title_bar != config::TitleBarMode::Native;
    let layered = cfg.window.opacity < 100;
    titlebar::set_frameless(frameless);
    let dropped = hotkey.map(|_| {
        let area = quake::screen_under_pointer().area;
        dropdown::place(area, cfg.window.dropdown_height)
    });
    let hwnd = unsafe {
        let hinst = GetModuleHandleW(null());
        let class = wide("mittens-terminal");
        let (big_icon, small_icon) = icon::pair(GetDpiForSystem());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: big_icon,
            hCursor: LoadCursorW(null_mut(), IDC_IBEAM),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: small_icon,
        };
        RegisterClassExW(&wc);
        let wtitle = wide(&title);
        let (extended, style, at) = match dropped {
            Some(r) => (WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP | WS_SYSMENU, r),
            None => (
                0,
                WS_OVERLAPPEDWINDOW,
                Rect::new(CW_USEDEFAULT, CW_USEDEFAULT, 800, 600),
            ),
        };
        let extended = extended | if layered { WS_EX_LAYERED } else { 0 };
        let hwnd = CreateWindowExW(
            extended,
            class.as_ptr(),
            wtitle.as_ptr(),
            style,
            at.x,
            at.y,
            at.w,
            at.h,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return report("mittens: could not create the window");
        }

        // A layered window stays invisible until it is told how solid to be.
        if layered {
            opacity::set_alpha(hwnd, cfg.window.alpha(true));
        }
        titlebar::add_system_menu(hwnd);

        fonts.set_dpi(GetDpiForWindow(hwnd));
        icon::apply(hwnd, fonts.dpi);
        let (cw, ch) = fonts.pixels_for(cols, rows);
        let mut r = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        if !frameless {
            AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, fonts.dpi);
        }
        if dropped.is_none() {
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOMOVE | SWP_NOZORDER,
            );
        }

        if cfg.window.dark_title_bar {
            let on: i32 = 1;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &on as *const i32 as _,
                4,
            );
        }
        hwnd
    };

    let hotkey = hotkey.filter(|&key| quake::register(hwnd, key));
    let start_hidden = args.hidden && hotkey.is_some();

    let renderer = Renderer::new(fonts, hwnd, layered);
    let mut keymap = Keymap::defaults();
    for problem in keymap.apply(&cfg.shortcuts.keys) {
        notes += &format!("\x1b[33mmittens: {problem}\x1b[0m\r\n");
    }
    if opening.layout.is_none() {
        let mut terminal = Terminal::new(&cfg, GridSize { cols, rows });
        let cell = (renderer.fonts.cell_w as u16, renderer.fonts.cell_h as u16);
        let profile = spec.as_ref().and_then(|s| s.profile.clone());
        let pane_theme = theme.for_profile(&profile_themes, profile.as_deref());
        if !notes.is_empty() {
            terminal.feed(notes.as_bytes(), pane_theme, cell);
        }
        let mut place = Place::default();
        place.cwd = spec.as_ref().and_then(|s| s.cwd.clone());
        if let Some(bytes) = &replay {
            place.reported = reported_folder(terminal.feed(bytes, pane_theme, cell));
        }
        session.push_tab(Pane {
            id: first_id,
            terminal,
            pty,
            title: None,
            label,
            profile,
            started: start,
            place,
        });
    }
    let app = App {
        hwnd,
        theme,
        profile_themes,
        cfg: cfg.clone(),
        keymap,
        session,
        rx,
        tx,
        spec,
        replay,
        layers: Layers {
            fills: Vec::new(),
            title_fills: Vec::new(),
            title_top: Vec::new(),
            bar: None,
            title: None,
            search: None,
            notice: None,
            spans: Vec::new(),
            dirty: true,
        },
        cells: (cols as i32, rows as i32),
        bar_override: None,
        drag: None,
        renderer,
        trail: TrailConfig::from_config(&cfg).map(CursorTrail::new),
        trail_key: (0, 0, 0, 0, 0),
        trail_timer: false,
        last_bell: None,
        place_armed: false,
        screenshot: args.screenshot.clone(),
        shared: shared.clone(),
        focused: !start_hidden,
        joiner: Utf16Joiner::default(),
        kitty_down: [false; 512],
        wheel: Wheel::default(),
        pointer: Pointer::default(),
        title: TitleBar::new(&cfg),
        cli_config: args.config.clone(),
        config_path: args.config.clone().or_else(config::default_path),
        reload: Reload::new(args.config.clone().or_else(config::default_path).as_deref()),
        cli_shell: args.shell.clone(),
        cli_directory: folder,
        cli_profile: args.profile.clone(),
        base_font_size: cfg.font.size,
        bench: args.bench,
        first_frame_ms: None,
        last_paint: Instant::now(),
        urgent: true,
        typed_at: None,
        frame_timer: false,
        renderer_choice,
        gpu_thread: None,
        shown_ms: None,
        conpty,
        reply_parsed: false,
        typing: Default::default(),
        search: None,
        hints: None,
        notice: None,
        quake: hotkey.map(Quake::new),
        layered,
    };
    APP.with(|cell| *cell.borrow_mut() = Some(app));
    with_app(|a| {
        if let Some(saved) = &opening.layout {
            a.restore(saved, &notes);
            if a.session
                .tabs
                .iter()
                .any(|t| t.panes.iter().any(|p| p.pty.is_some()))
            {
                a.conpty = conpty_label();
            }
        }
        a.on_resize();
        a.place_soon();
        if key_taken {
            let key = &a.cfg.window.dropdown_hotkey;
            let text = format!("Another program has {key}: this is a normal window");
            a.notify_for(&text, 6000);
        } else if args.dropdown && !dropdown {
            let text = "The drop-down window is turned off in Settings: this is a normal window";
            a.notify_for(text, 6000);
        }
    });
    for name in &startup_commands {
        if let Some(Some(cmd)) = parse_command(name) {
            with_app(|a| a.run_command(cmd));
        }
    }

    if let Some(ms) = args.exit_after.or(args.screenshot.as_ref().map(|_| 4000)) {
        unsafe { SetTimer(hwnd, TIMER_EXIT, ms.clamp(1, u32::MAX as u64) as u32, None) };
    }

    shared.hwnd.store(hwnd as isize, SeqCst);
    shared.pending.store(true, SeqCst);
    shared.post(WM_APP_PTY, 0);

    // 4. Set up Direct3D on a helper thread. The thread starts only now that
    //    the window exists: loading the graphics driver while a window is
    //    being created can deadlock in the DLL loader on some setups.
    let mut quit = false;
    if renderer_choice != RendererChoice::Gdi {
        let done = shared.clone();
        let target = hwnd as isize;
        let thread = std::thread::spawn(move || {
            let device = Device::create(target);
            done.gpu_done_us.store(done.now_us(), SeqCst);
            done.post(WM_APP_GPU, 0);
            device
        });
        with_app(|a| a.gpu_thread = Some(thread));
    }

    if renderer_choice == RendererChoice::Gpu {
        quit = wait_for_gpu(FORCED_GPU_WAIT);
        with_app(|a| a.give_up_on_gpu());
    } else if renderer_choice == RendererChoice::Auto && under_wine() {
        quit = wait_for_gpu(GPU_WAIT);
        with_app(|a| a.give_up_on_gpu());
    } else if renderer_choice == RendererChoice::Auto {
        unsafe { SetTimer(hwnd, TIMER_GPU_DEADLINE, GPU_WAIT.as_millis() as u32, None) };
    }

    unsafe {
        if !quit {
            if !start_hidden {
                ShowWindow(hwnd, SW_SHOW);
                UpdateWindow(hwnd);
            }
            // Some setups (seen under Wine) drop the very first frame of a window
            // that was just shown; one more costs about a millisecond.
            SetTimer(hwnd, TIMER_REPAINT, 50, None);
            SetTimer(hwnd, TIMER_RELOAD, RELOAD_TICK, None);
            with_app(|a| {
                if a.bench {
                    a.shown_ms = Some(a.shared.start.elapsed().as_secs_f64() * 1000.0);
                    a.bench_title();
                }
            });
        }

        let mut msg: MSG = std::mem::zeroed();
        while !quit && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if settings::takes(&msg) {
                continue;
            }
            let handled = match msg.message {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    with_app(|a| a.on_keydown(msg.wParam as VIRTUAL_KEY, msg.lParam))
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    with_app(|a| a.on_keyup(msg.wParam as VIRTUAL_KEY, msg.lParam))
                }
                _ => None,
            };
            if handled == Some(true) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    APP.with(|cell| {
        if let Some(mut app) = cell.borrow_mut().take() {
            app.kill_all();
        }
    });
}
