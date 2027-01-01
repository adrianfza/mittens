//! The window procedure.

use super::*;

const WM_MOUSELEAVE: u32 = 0x02A3;

pub(super) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                if with_app(|a| a.paint()).is_some() {
                    return 0;
                }
            }
            WM_ERASEBKGND => return 1,
            WM_HOTKEY => {
                quake::on_hotkey(hwnd);
                return 0;
            }
            WM_SIZE => {
                if wp != SIZE_MINIMIZED as usize {
                    with_app(|a| a.on_resize());
                }
                return 0;
            }
            WM_APP_PTY => {
                match with_app(|a| a.on_pty_output()) {
                    Some(true) => {
                        UpdateWindow(hwnd);
                    }
                    Some(false) => {}
                    None => {
                        PostMessageW(hwnd, WM_APP_PTY, 0, 0);
                    }
                }
                return 0;
            }
            WM_TIMER if wp == TIMER_REPAINT => {
                KillTimer(hwnd, TIMER_REPAINT);
                if with_app(|a| a.redraw_now()).is_none() {
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            WM_TIMER if wp == TIMER_SYNC => {
                with_app(|a| a.on_sync_timer());
                return 0;
            }
            WM_TIMER if wp == TIMER_GPU_DEADLINE => {
                KillTimer(hwnd, TIMER_GPU_DEADLINE);
                with_app(|a| a.give_up_on_gpu());
                return 0;
            }
            WM_TIMER if wp == TIMER_EXIT => {
                if with_app(|a| a.gpu_thread.is_some()) == Some(true) {
                    return 0;
                }
                KillTimer(hwnd, TIMER_EXIT);
                with_app(|a| a.redraw_now());
                UpdateWindow(hwnd);
                let path = with_app(|a| a.screenshot.take()).flatten();
                if let Some(path) = path
                    && let Err(e) = save_screenshot(hwnd, &path)
                {
                    eprintln!("mittens: can't save the screenshot: {e}");
                }
                DestroyWindow(hwnd);
                return 0;
            }
            WM_TIMER if wp == TIMER_SELECT => {
                with_app(|a| a.on_select_tick());
                return 0;
            }
            WM_TIMER if wp == TIMER_RELOAD => {
                with_app(|a| a.reload_check());
                return 0;
            }
            WM_TIMER if wp == TIMER_PLACE => {
                with_app(|a| a.on_place_timer());
                return 0;
            }
            WM_TIMER if wp == TIMER_NOTICE => {
                with_app(|a| a.end_notice());
                return 0;
            }
            WM_TIMER if wp == TIMER_TITLE => {
                with_app(|a| a.on_title_timer());
                return 0;
            }
            WM_APP_PACE => {
                pacer::tick_taken();
                with_app(|a| a.on_pace());
                return 0;
            }
            WM_TIMER if wp == TIMER_TRAIL => {
                // Windows paints nothing for a hidden or minimized window, so a trail that was
                // moving would never finish and its timer would keep waking the program.
                let unseen = IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0;
                with_app(|a| {
                    if unseen {
                        a.stop_trail();
                    } else {
                        a.redraw_now();
                    }
                });
                return 0;
            }
            WM_TIMER if wp == TIMER_FRAME => {
                KillTimer(hwnd, TIMER_FRAME);
                with_app(|a| {
                    a.frame_timer = false;
                    a.redraw_now();
                });
                return 0;
            }
            WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION => {
                with_app(|a| a.place_ime());
            }
            WM_CHAR | WM_SYSCHAR => {
                with_app(|a| a.on_char(wp as u16, msg == WM_SYSCHAR));
                return 0;
            }
            WM_MOUSEWHEEL => {
                let mut pt = POINT {
                    x: (lp & 0xffff) as i16 as i32,
                    y: ((lp >> 16) & 0xffff) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut pt);
                let delta = ((wp >> 16) & 0xffff) as u16 as i16;
                with_app(|a| a.on_wheel(delta, pt.x, pt.y));
                return 0;
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let (x, y) = mouse_pos(lp);
                let button = match msg {
                    WM_LBUTTONDOWN => mouse::Button::Left,
                    WM_RBUTTONDOWN => mouse::Button::Right,
                    _ => mouse::Button::Middle,
                };
                match with_app(|a| a.on_button_down(button, x, y)) {
                    Some(Down::Capture) => {
                        SetCapture(hwnd);
                    }
                    Some(Down::CloseWindow) => {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    Some(Down::Menu) => {
                        let mut pt = POINT { x, y };
                        ClientToScreen(hwnd, &mut pt);
                        titlebar::pop_up(hwnd, pt.x, pt.y, titlebar::Which::TitleBar);
                    }
                    Some(Down::MoveWindow) => {
                        let mut pt = POINT { x, y };
                        ClientToScreen(hwnd, &mut pt);
                        let at = (pt.x as u16 as u32 | (pt.y as u16 as u32) << 16) as i32;
                        ReleaseCapture();
                        PostMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, at as isize);
                    }
                    _ => {}
                }
                return 0;
            }
            WM_NCCALCSIZE if titlebar::frameless() => {
                return titlebar::calc_size(hwnd, wp, lp);
            }
            WM_NCHITTEST if titlebar::frameless() => {
                let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
                if let Some(hit) = with_app(|a| a.nc_hit(x, y)) {
                    return hit;
                }
            }
            WM_NCMOUSEMOVE if titlebar::frameless() => {
                let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
                with_app(|a| a.on_nc_move(wp as u32, x, y));
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK
                if titlebar::frameless() && wp == HTMAXBUTTON as usize =>
            {
                with_app(|a| a.nc_button_down());
                return 0;
            }
            WM_NCLBUTTONUP if titlebar::frameless() => {
                let on_maximize = wp == HTMAXBUTTON as usize;
                with_app(|a| a.nc_button_up(on_maximize));
                if on_maximize {
                    return 0;
                }
            }
            WM_NCRBUTTONDOWN
                if titlebar::frameless()
                    && (wp == HTCAPTION as usize || wp == HTMAXBUTTON as usize) =>
            {
                return 0;
            }
            WM_NCRBUTTONUP
                if titlebar::frameless()
                    && (wp == HTCAPTION as usize || wp == HTMAXBUTTON as usize) =>
            {
                let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
                titlebar::pop_up(hwnd, x, y, titlebar::Which::TitleBar);
                return 0;
            }
            WM_APP_FRAME => {
                titlebar::refresh_frame(hwnd);
                return 0;
            }
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let (x, y) = mouse_pos(lp);
                let button = match msg {
                    WM_LBUTTONUP => mouse::Button::Left,
                    WM_RBUTTONUP => mouse::Button::Right,
                    _ => mouse::Button::Middle,
                };
                let (menu, holding) = with_app(|a| {
                    let menu = a.on_button_up(button, x, y);
                    (menu, a.pointer.holding() || a.drag.is_some())
                })
                .unwrap_or((false, false));
                if !holding && GetCapture() == hwnd {
                    ReleaseCapture();
                }
                if menu {
                    let mut pt = POINT { x, y };
                    ClientToScreen(hwnd, &mut pt);
                    titlebar::pop_up(hwnd, pt.x, pt.y, titlebar::Which::Terminal);
                }
                return 0;
            }
            WM_CAPTURECHANGED => {
                with_app(|a| a.on_capture_lost());
                return 0;
            }
            WM_MOUSEMOVE => {
                let (x, y) = mouse_pos(lp);
                with_app(|a| a.on_mouse_move(x, y));
                return 0;
            }
            WM_MOUSELEAVE => {
                with_app(|a| a.on_mouse_leave());
                return 0;
            }
            WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                let cursor = with_app(|a| a.cursor_at(pt.x, pt.y)).unwrap_or(IDC_IBEAM);
                SetCursor(LoadCursorW(null_mut(), cursor));
                return 1;
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                with_app(|a| {
                    a.focused = msg == WM_SETFOCUS;
                    if !a.focused {
                        a.close_hints();
                    }
                    let id = a.tab().active;
                    a.report_focus(id, a.focused);
                    a.apply_opacity();
                    a.redraw_now();
                });
                return 0;
            }
            WM_DPICHANGED => {
                let dpi = (wp & 0xffff) as u32;
                with_app(|a| a.renderer.fonts.set_dpi(dpi));
                icon::apply(hwnd, dpi);
                if with_app(|a| a.quake.is_some()) == Some(true) {
                    with_app(|a| a.on_resize());
                    return 0;
                }
                let r = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return 0;
            }
            // A lone Alt press would otherwise open the (invisible) window menu.
            WM_SYSCOMMAND if (wp & 0xfff0) as u32 == SC_KEYMENU && lp == 0 => return 0,
            WM_SYSCOMMAND if (wp & 0xfff0) as u32 == titlebar::IDM_MENU => {
                titlebar::pop_up_at_pointer(hwnd, titlebar::Which::Terminal);
                return 0;
            }
            WM_SYSCOMMAND if (wp & 0xfff0) as u32 == titlebar::IDM_TITLE_BAR => {
                with_app(|a| a.toggle_title_bar());
                return 0;
            }
            WM_APP_MENU => {
                titlebar::pop_up_at_pointer(hwnd, titlebar::Which::Terminal);
                return 0;
            }
            WM_APP_NORMAL => {
                quake::become_normal(hwnd);
                return 0;
            }
            WM_APP_SETTINGS => {
                settings::open(hwnd);
                return 0;
            }
            WM_APP_GPU => {
                if with_app(|a| a.on_gpu_ready()).is_none() {
                    PostMessageW(hwnd, WM_APP_GPU, 0, 0);
                } else {
                    UpdateWindow(hwnd);
                }
                return 0;
            }
            WM_APP_EXIT => {
                match with_app(|a| a.on_exit(wp as PaneId, lp as u32)) {
                    Some(true) => {
                        DestroyWindow(hwnd);
                    }
                    Some(false) => {}
                    None => {
                        PostMessageW(hwnd, WM_APP_EXIT, wp, lp);
                    }
                }
                return 0;
            }
            WM_CLOSE => {
                with_app(|a| a.kill_all());
                DestroyWindow(hwnd);
                return 0;
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}
