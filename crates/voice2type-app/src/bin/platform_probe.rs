#![cfg_attr(not(target_os = "windows"), allow(dead_code, unused_imports))]

use std::env;
use std::process::ExitCode;

#[cfg(target_os = "windows")]
mod win_probe {
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::mem::size_of;
    use std::process::ExitCode;
    use std::thread;
    use std::time::{Duration, Instant};

    use voice2type_core::config::{InsertionMode, PasteChord};
    use voice2type_core::shortcut::{Shortcut, ShortcutAction};
    use voice2type_platform::{
        ClipboardSnapshot, HotkeyManager, HotkeyState, OverlayEvent, OverlayPlacement, TargetState,
        capture_target, insert_text, monitor_areas, read_unicode_text, recheck_target,
        spawn_overlay, write_unicode_text,
    };
    use voice2type_ui::{LanguageOption, MicState, OverlayModel};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput,
        VIRTUAL_KEY, VK_CONTROL, VK_LMENU, VK_SPACE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, ES_AUTOVSCROLL,
        ES_MULTILINE, ES_WANTRETURN, FindWindowExW, FindWindowW, GW_OWNER, GWL_EXSTYLE,
        GWLP_USERDATA, GetClassNameW, GetForegroundWindow, GetMessageW, GetWindow,
        GetWindowLongPtrW, GetWindowRect, GetWindowTextW, IsWindowVisible, PM_REMOVE, PeekMessageW,
        PostQuitMessage, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetCursorPos,
        SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        TranslateMessage, WINDOW_STYLE, WM_CREATE, WM_DESTROY, WM_LBUTTONDOWN, WM_NCCREATE,
        WM_PARENTNOTIFY, WM_QUIT, WM_RBUTTONDOWN, WM_SETFOCUS, WM_SETFONT, WM_SETTEXT, WM_TIMER,
        WNDCLASSW, WS_BORDER, WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_VISIBLE, WS_VSCROLL,
    };

    struct SpyState {
        log_path: String,
        last_foreground: isize,
        edit_hwnd: isize,
    }

    unsafe extern "system" fn spy_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            match message {
                WM_NCCREATE => {
                    let create =
                        lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
                    let state = (*create).lpCreateParams as *mut SpyState;
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
                WM_CREATE => {
                    let state = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SpyState);
                    let edit = CreateWindowExW(
                        windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                        windows::core::w!("EDIT"),
                        windows::core::w!(""),
                        WS_CHILD
                            | WS_VISIBLE
                            | WS_BORDER
                            | WS_VSCROLL
                            | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32),
                        8,
                        8,
                        600,
                        300,
                        Some(hwnd),
                        None,
                        None,
                        None,
                    );
                    if let Ok(edit) = edit {
                        state.edit_hwnd = edit.0 as isize;
                    }
                    LRESULT(0)
                }
                WM_SETFONT => {
                    let state = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SpyState);
                    if state.edit_hwnd != 0 {
                        SendMessageW(
                            HWND(state.edit_hwnd as *mut _),
                            WM_SETFONT,
                            Some(wparam),
                            Some(lparam),
                        );
                    }
                    LRESULT(0)
                }
                WM_SETFOCUS => {
                    let state = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SpyState);
                    if state.edit_hwnd != 0 {
                        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(HWND(
                            state.edit_hwnd as *mut _,
                        )));
                    }
                    LRESULT(0)
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                    let state = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SpyState);
                    if let Ok(mut file) = OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&state.log_path)
                    {
                        let button = if message == WM_LBUTTONDOWN {
                            "left"
                        } else {
                            "right"
                        };
                        let x = (lparam.0 & 0xFFFF) as u16 as i16;
                        let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16;
                        let _ =
                            writeln!(file, "click {button} hwnd={} x={x} y={y}", hwnd.0 as isize);
                    }
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
                WM_PARENTNOTIFY => {
                    let event = (wparam.0 & 0xFFFF) as u32;
                    if event == WM_LBUTTONDOWN || event == WM_RBUTTONDOWN {
                        let state = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SpyState);
                        if let Ok(mut file) = OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&state.log_path)
                        {
                            let button = if event == WM_LBUTTONDOWN {
                                "child-left"
                            } else {
                                "child-right"
                            };
                            let x = (lparam.0 & 0xFFFF) as u16 as i16;
                            let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16;
                            let _ = writeln!(
                                file,
                                "click {button} hwnd={} x={x} y={y}",
                                hwnd.0 as isize
                            );
                        }
                    }
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
                WM_TIMER => {
                    let state = &mut *(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SpyState);
                    let foreground = GetForegroundWindow();
                    let foreground_id = foreground.0 as isize;
                    if foreground_id != state.last_foreground {
                        state.last_foreground = foreground_id;
                        let mut class_buffer = [0u16; 128];
                        let length = GetClassNameW(foreground, &mut class_buffer);
                        let class_name =
                            String::from_utf16_lossy(&class_buffer[..length.max(0) as usize]);
                        let mut title_buffer = [0u16; 256];
                        let title_length = GetWindowTextW(foreground, &mut title_buffer);
                        let title =
                            String::from_utf16_lossy(&title_buffer[..title_length.max(0) as usize]);
                        if let Ok(mut file) = OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&state.log_path)
                        {
                            let _ = writeln!(
                                file,
                                "foreground {foreground_id} class=[{class_name}] title=[{title}]"
                            );
                        }
                    }
                    LRESULT(0)
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, message, wparam, lparam),
            }
        }
    }

    pub fn run_spy_target(title: &str, log_path: &str) -> ExitCode {
        unsafe {
            let instance: HINSTANCE = match GetModuleHandleW(None) {
                Ok(module) => HINSTANCE(module.0),
                Err(error) => {
                    eprintln!("module handle: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let class_name = windows::core::w!("V2TSpyTargetWindow");
            let class = WNDCLASSW {
                lpfnWndProc: Some(spy_proc),
                hInstance: instance,
                lpszClassName: class_name,
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(6 as *mut _),
                ..std::mem::zeroed()
            };
            windows::Win32::UI::WindowsAndMessaging::RegisterClassW(&class);
            let state = Box::into_raw(Box::new(SpyState {
                log_path: log_path.to_string(),
                last_foreground: isize::MIN,
                edit_hwnd: 0,
            }));
            let wide_title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
            let hwnd = match CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                class_name,
                windows::core::PCWSTR(wide_title.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                120,
                120,
                720,
                420,
                None,
                None,
                Some(instance),
                Some(state as *const _ as *const _),
            ) {
                Ok(hwnd) => hwnd,
                Err(error) => {
                    eprintln!("create window: {error}");
                    return ExitCode::FAILURE;
                }
            };
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
                let _ = writeln!(
                    file,
                    "started {} pid={}",
                    hwnd.0 as isize,
                    std::process::id()
                );
            }
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            SetTimer(Some(hwnd), 1, 10, None);
            let mut message = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                if message.message == WM_QUIT {
                    break;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let _ = DestroyWindow(hwnd);
            ExitCode::SUCCESS
        }
    }

    fn emit(line: &str) {
        println!("{line}");
        let _ = std::io::stdout().flush();
    }

    fn synth_key(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if key_up {
                        windows::Win32::UI::Input::KeyboardAndMouse::KEYEVENTF_KEYUP
                    } else {
                        windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0)
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn pump_messages() {
        let mut message = windows::Win32::UI::WindowsAndMessaging::MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            let _ = unsafe { TranslateMessage(&message) };
            unsafe { windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&message) };
        }
    }

    fn send(inputs: &[INPUT]) {
        let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
        assert_eq!(
            sent as usize,
            inputs.len(),
            "SendInput rejected synthetic keys"
        );
    }

    pub fn run_hotkey_probe() -> ExitCode {
        let mut manager = match HotkeyManager::new() {
            Ok(manager) => manager,
            Err(error) => {
                emit(&format!(
                    "{{\"ok\":false,\"stage\":\"manager\",\"error\":\"{error}\"}}"
                ));
                return ExitCode::FAILURE;
            }
        };
        let talk = Shortcut::parse("Ctrl+Alt+Space").unwrap();
        let pause = Shortcut::parse("Ctrl+Alt+P").unwrap();
        let register_talk = manager.register(ShortcutAction::Talk, talk);
        let register_pause = manager.register(ShortcutAction::PauseResume, pause);
        emit(&format!(
            "{{\"stage\":\"register\",\"talk_ok\":{},\"pause_ok\":{}}}",
            register_talk.is_ok(),
            register_pause.is_ok()
        ));
        if let Err(error) = register_talk {
            emit(&format!(
                "{{\"ok\":false,\"stage\":\"register_talk\",\"error\":\"{error}\"}}"
            ));
            return ExitCode::FAILURE;
        }
        let conflict = manager.register(ShortcutAction::PauseResume, talk);
        let conflict_text = match &conflict {
            Ok(()) => "none".to_string(),
            Err(error) => error.to_string().replace('"', "'"),
        };
        emit(&format!(
            "{{\"stage\":\"conflict\",\"rejected\":{},\"error\":\"{conflict_text}\"}}",
            conflict.is_err()
        ));
        let _ = manager.register(ShortcutAction::PauseResume, pause);
        let talk_pressed_before = manager.poll();
        let _ = talk_pressed_before;
        thread::sleep(Duration::from_millis(80));
        send(&[
            synth_key(VK_CONTROL, false),
            synth_key(VK_LMENU, false),
            synth_key(VK_SPACE, false),
        ]);
        thread::sleep(Duration::from_millis(120));
        pump_messages();
        send(&[
            synth_key(VK_SPACE, true),
            synth_key(VK_LMENU, true),
            synth_key(VK_CONTROL, true),
        ]);
        thread::sleep(Duration::from_millis(40));
        pump_messages();
        let mut pressed = false;
        let mut released = false;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(3) && !(pressed && released) {
            pump_messages();
            while let Some(event) = manager.poll() {
                if event.action == ShortcutAction::Talk {
                    match event.state {
                        HotkeyState::Pressed => pressed = true,
                        HotkeyState::Released => released = true,
                    }
                }
            }
            thread::sleep(Duration::from_millis(15));
        }
        manager.unregister_all();
        emit(&format!(
            "{{\"ok\":{},\"stage\":\"events\",\"pressed\":{pressed},\"released\":{released},\"conflict_rejected\":{}}}",
            pressed && released && conflict.is_err(),
            conflict.is_err()
        ));
        if pressed && released && conflict.is_err() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn find_child_edit(parent: HWND) -> Option<HWND> {
        let edit_class = windows::core::w!("EDIT");
        for _ in 0..40 {
            if let Ok(edit) = unsafe { FindWindowExW(Some(parent), None, edit_class, None) }
                && !edit.0.is_null()
            {
                return Some(edit);
            }
            thread::sleep(Duration::from_millis(25));
        }
        None
    }

    fn edit_text(edit: HWND) -> String {
        let mut buffer = vec![0u16; 4096];
        let length = unsafe {
            SendMessageW(
                edit,
                windows::Win32::UI::WindowsAndMessaging::WM_GETTEXT,
                Some(WPARAM(buffer.len())),
                Some(LPARAM(buffer.as_mut_ptr() as isize)),
            )
        };
        let length = length.0.max(0) as usize;
        String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
    }

    fn set_edit_text(edit: HWND, text: &str) {
        let wide = wide(text);
        unsafe {
            SendMessageW(
                edit,
                WM_SETTEXT,
                Some(WPARAM(0)),
                Some(LPARAM(wide.as_ptr() as isize)),
            );
        }
    }

    struct ClipboardCustomFormat(u32);

    impl ClipboardCustomFormat {
        fn new(name: &str) -> Self {
            let wide = wide(name);
            Self(unsafe { RegisterClipboardFormatW(windows::core::PCWSTR(wide.as_ptr())) })
        }
    }

    fn json_escape(text: &str) -> String {
        let mut out = String::new();
        for ch in text.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out
    }

    pub fn run_clipboard_insert(
        spy_path: &str,
        text_file: &str,
        custom_name: &str,
        mode_name: &str,
        log_path: &str,
    ) -> ExitCode {
        let expected = match std::fs::read_to_string(text_file) {
            Ok(text) => text.trim_end_matches(['\r', '\n']).to_string(),
            Err(error) => {
                emit(&format!(
                    "{{\"ok\":false,\"error\":\"read text: {error}\"}}"
                ));
                return ExitCode::FAILURE;
            }
        };
        let _ = std::fs::write(log_path, "");
        let title = format!("V2T Clipboard Probe {}", std::process::id());
        let spawn = std::process::Command::new(spy_path)
            .arg("spy-target")
            .arg("--title")
            .arg(&title)
            .arg("--log")
            .arg(log_path)
            .spawn();
        let mut child = match spawn {
            Ok(child) => child,
            Err(error) => {
                emit(&format!(
                    "{{\"ok\":false,\"error\":\"spawn spy: {error}\"}}"
                ));
                return ExitCode::FAILURE;
            }
        };
        let title_wide = wide(&title);
        let mut spy_hwnd = HWND::default();
        for _ in 0..100 {
            if let Ok(hwnd) = unsafe {
                FindWindowW(
                    windows::core::w!("V2TSpyTargetWindow"),
                    windows::core::PCWSTR(title_wide.as_ptr()),
                )
            } && !hwnd.0.is_null()
            {
                spy_hwnd = hwnd;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        if spy_hwnd.0.is_null() {
            let _ = child.kill();
            emit("{\"ok\":false,\"error\":\"spy window not found\"}");
            return ExitCode::FAILURE;
        }
        let edit = match find_child_edit(spy_hwnd) {
            Some(edit) => edit,
            None => {
                let _ = child.kill();
                emit("{\"ok\":false,\"error\":\"spy edit control not found\"}");
                return ExitCode::FAILURE;
            }
        };
        thread::sleep(Duration::from_millis(250));
        if !focus_foreign_window(spy_hwnd) {
            let _ = unsafe { DestroyWindow(spy_hwnd) };
            let _ = child.kill();
            let _ = child.wait();
            emit("{\"ok\":false,\"error\":\"could not move foreground focus to the spy target\"}");
            return ExitCode::FAILURE;
        }
        thread::sleep(Duration::from_millis(200));
        set_edit_text(edit, "");

        let original_text = "Voice2Type pre-existing clipboard ✓ বাংলা";
        let custom_format = ClipboardCustomFormat::new(custom_name);
        let custom_payload: Vec<u8> = vec![0x56, 0x32, 0x54, 0x00, 0x01, 0x02, 0x03, 0xFE, 0xFF];
        let prefill_ok = prefill_clipboard(original_text, custom_format.0, &custom_payload);
        let _ = write_unicode_text;
        let target = capture_target(Duration::from_millis(200));
        let mode = match mode_name {
            "direct" => InsertionMode::Direct,
            "clipboard" => InsertionMode::Clipboard,
            _ => InsertionMode::Auto,
        };
        if target.hwnd != spy_hwnd.0 as isize {
            let _ = unsafe { DestroyWindow(spy_hwnd) };
            let _ = child.kill();
            let _ = child.wait();
            emit(&format!(
                "{{\"ok\":false,\"error\":\"target is not the spy window; refused to insert\",\"target_class\":\"{}\"}}",
                json_escape(&target.class_name)
            ));
            return ExitCode::FAILURE;
        }
        let snapshot_before = ClipboardSnapshot::capture(64 * 1024 * 1024);
        let snapshot_has_custom = snapshot_before
            .as_ref()
            .map(|snapshot| snapshot.formats().contains(&custom_format.0))
            .unwrap_or(false);
        let report = insert_text(&expected, mode, PasteChord::Auto, &target);
        thread::sleep(Duration::from_millis(150));
        let actual = edit_text(edit);
        let recheck = recheck_target(&target, Duration::from_millis(200));
        let restored_text = read_unicode_text().unwrap_or(None);
        let restored_custom = read_custom_format(custom_format.0);
        let clipboard_text_restored = restored_text.as_deref() == Some(original_text);
        let clipboard_custom_restored =
            restored_custom.as_deref() == Some(custom_payload.as_slice());
        let snapshot_complete = snapshot_before
            .as_ref()
            .map(|s| s.is_complete())
            .unwrap_or(false);
        let ok = report.inserted
            && actual == expected
            && clipboard_text_restored
            && clipboard_custom_restored
            && recheck.valid
            && target.state != TargetState::NonEditable;
        emit(&format!(
            "{{\"ok\":{ok},\"stage\":\"clipboard_insert\",\"mode\":\"{mode_name}\",\"inserted\":{},\"method\":\"{:?}\",\"target_state\":\"{:?}\",\"target_class\":\"{}\",\"target_exe\":\"{}\",\"target_detail\":\"{}\",\"detail\":\"{}\",\"expected_len\":{},\"actual_len\":{},\"exact_text_match\":{},\"clipboard_snapshot_complete\":{snapshot_complete},\"clipboard_snapshot_has_custom\":{snapshot_has_custom},\"prefill_ok\":{prefill_ok},\"clipboard_text_restored\":{clipboard_text_restored},\"clipboard_custom_restored\":{clipboard_custom_restored},\"recheck_valid\":{},\"report\":\"{}\",\"actual\":\"{}\"}}",
            report.inserted,
            report.method,
            target.state,
            target.class_name,
            target.exe_name,
            target.detail,
            report.detail.replace('"', "'"),
            expected.encode_utf16().count(),
            actual.encode_utf16().count(),
            actual == expected,
            recheck.valid,
            json_escape(&report.detail),
            json_escape(&actual)
        ));
        let _ = unsafe { DestroyWindow(spy_hwnd) };
        let _ = child.kill();
        let _ = child.wait();
        if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    fn focus_foreign_window(window: HWND) -> bool {
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, GetWindowThreadProcessId, IsWindowVisible,
        };
        unsafe {
            let current_thread = GetCurrentThreadId();
            for _ in 0..12 {
                if GetForegroundWindow().0 == window.0 {
                    return true;
                }
                let _ = ShowWindow(window, SW_SHOW);
                let _ = BringWindowToTop(window);
                send(&[synth_key(VK_LMENU, false), synth_key(VK_LMENU, true)]);
                windows::Win32::UI::WindowsAndMessaging::SwitchToThisWindow(window, true);
                let _ = SetForegroundWindow(window);
                let foreground = GetForegroundWindow();
                let foreground_thread = GetWindowThreadProcessId(foreground, None);
                let attached = foreground_thread != 0
                    && foreground_thread != current_thread
                    && AttachThreadInput(current_thread, foreground_thread, true).as_bool();
                let _ = SetForegroundWindow(window);
                if attached {
                    let _ = AttachThreadInput(current_thread, foreground_thread, false);
                }
                thread::sleep(Duration::from_millis(90));
                if GetForegroundWindow().0 == window.0 && IsWindowVisible(window).as_bool() {
                    return true;
                }
            }
            GetForegroundWindow().0 == window.0
        }
    }

    fn prefill_clipboard(text: &str, format: u32, payload: &[u8]) -> bool {
        use windows::Win32::Foundation::{HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows::Win32::System::Memory::{
            GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
        };
        unsafe fn put(format: u32, bytes: &[u8]) -> bool {
            unsafe {
                let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else {
                    return false;
                };
                let pointer = GlobalLock(global);
                if pointer.is_null() {
                    return false;
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer as *mut u8, bytes.len());
                let _ = GlobalUnlock(global);
                if SetClipboardData(format, Some(HANDLE(global.0))).is_err() {
                    let _ = HGLOBAL(global.0);
                    return false;
                }
                true
            }
        }
        let mut units: Vec<u16> = text.encode_utf16().collect();
        units.push(0);
        let text_bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_ne_bytes()).collect();
        unsafe {
            if OpenClipboard(None).is_err() {
                return false;
            }
            let ok = (|| -> bool {
                if EmptyClipboard().is_err() {
                    return false;
                }
                put(13, &text_bytes) && put(format, payload)
            })();
            let _ = CloseClipboard();
            ok
        }
    }

    fn read_custom_format(format: u32) -> Option<Vec<u8>> {
        use windows::Win32::Foundation::{HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
        unsafe {
            OpenClipboard(None).ok()?;
            let result = (|| -> Option<Vec<u8>> {
                let handle = GetClipboardData(format).ok()?;
                let global = HGLOBAL(handle.0);
                let size = GlobalSize(global);
                if size == 0 {
                    return None;
                }
                let pointer = GlobalLock(global);
                if pointer.is_null() {
                    return None;
                }
                let data = std::slice::from_raw_parts(pointer as *const u8, size).to_vec();
                let _ = GlobalUnlock(global);
                let _ = HANDLE::default();
                Some(data)
            })();
            let _ = CloseClipboard();
            result
        }
    }

    fn mouse_input(flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn mouse_click(right: bool) {
        let (down, up) = if right {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        send(&[mouse_input(down), mouse_input(up)]);
    }

    fn click_at(x: i32, y: i32, right: bool) {
        let _ = unsafe { SetCursorPos(x, y) };
        thread::sleep(Duration::from_millis(90));
        mouse_click(right);
    }

    fn drain_overlay_events(
        rx: &std::sync::mpsc::Receiver<OverlayEvent>,
        events: &mut Vec<OverlayEvent>,
    ) {
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
    }

    fn screen_pixel(x: i32, y: i32) -> (u8, u8, u8) {
        let hdc = unsafe { GetDC(None) };
        let color = unsafe { GetPixel(hdc, x, y) };
        unsafe {
            let _ = ReleaseDC(None, hdc);
        }
        let value = color.0;
        (
            (value & 0xFF) as u8,
            ((value >> 8) & 0xFF) as u8,
            ((value >> 16) & 0xFF) as u8,
        )
    }

    fn color_near(actual: (u8, u8, u8), expected: (u8, u8, u8), tolerance: i32) -> bool {
        (actual.0 as i32 - expected.0 as i32).abs() <= tolerance
            && (actual.1 as i32 - expected.1 as i32).abs() <= tolerance
            && (actual.2 as i32 - expected.2 as i32).abs() <= tolerance
    }

    pub fn run_overlay_probe(spy_path: &str, log_path: &str) -> ExitCode {
        voice2type_platform::enable_per_monitor_dpi_awareness();
        let _ = std::fs::write(log_path, "");
        let title = format!("V2T Overlay Probe {}", std::process::id());
        let mut child = match std::process::Command::new(spy_path)
            .arg("spy-target")
            .arg("--title")
            .arg(&title)
            .arg("--log")
            .arg(log_path)
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                emit(&format!(
                    "{{\"ok\":false,\"error\":\"spawn spy: {error}\"}}"
                ));
                return ExitCode::FAILURE;
            }
        };
        let title_wide = wide(&title);
        let mut spy_hwnd = HWND::default();
        for _ in 0..100 {
            if let Ok(hwnd) = unsafe {
                FindWindowW(
                    windows::core::w!("V2TSpyTargetWindow"),
                    windows::core::PCWSTR(title_wide.as_ptr()),
                )
            } && !hwnd.0.is_null()
            {
                spy_hwnd = hwnd;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        if spy_hwnd.0.is_null() {
            let _ = child.kill();
            emit("{\"ok\":false,\"error\":\"spy window not found\"}");
            return ExitCode::FAILURE;
        }
        let Some(edit) = find_child_edit(spy_hwnd) else {
            let _ = child.kill();
            emit("{\"ok\":false,\"error\":\"spy edit control not found\"}");
            return ExitCode::FAILURE;
        };
        thread::sleep(Duration::from_millis(250));
        if !focus_foreign_window(spy_hwnd) {
            let _ = child.kill();
            let _ = child.wait();
            emit("{\"ok\":false,\"error\":\"could not move foreground focus to the spy target\"}");
            return ExitCode::FAILURE;
        }
        thread::sleep(Duration::from_millis(250));
        set_edit_text(edit, "");

        let monitors = monitor_areas();
        let primary = monitors
            .iter()
            .find(|monitor| {
                monitor.x <= 0
                    && 0 < monitor.x + monitor.width
                    && monitor.y <= 0
                    && 0 < monitor.y + monitor.height
            })
            .or_else(|| monitors.first())
            .copied();
        let Some(primary) = primary else {
            let _ = child.kill();
            let _ = child.wait();
            emit("{\"ok\":false,\"error\":\"no monitors reported\"}");
            return ExitCode::FAILURE;
        };
        let ppp = primary.dpi_scale();
        let work = primary.work_area();
        let cx_px = (primary.work_left + (primary.work_right - primary.work_left) / 2) as f32;
        let cy_px = (primary.work_top + (primary.work_bottom - primary.work_top) / 2) as f32;
        let placement = OverlayPlacement::from_monitor((cx_px / ppp, cy_px / ppp), ppp, work);
        let mic_px = placement.mic_center_px;
        let spy_x = (mic_px.0 as i32 - 300).max(primary.x);
        let spy_y = (mic_px.1 as i32 - 180).max(primary.y);
        let _ = unsafe {
            SetWindowPos(
                spy_hwnd,
                None,
                spy_x,
                spy_y,
                600,
                360,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        thread::sleep(Duration::from_millis(150));
        let mut spy_rect = windows::Win32::Foundation::RECT::default();
        let _ = unsafe { GetWindowRect(spy_hwnd, &mut spy_rect) };

        let mut model = OverlayModel {
            state: MicState::Idle,
            mic_logical_px: 40.0,
            opacity: 1.0,
            live_text: true,
            continuous_on: true,
            continuous_paused: false,
            dark: false,
            reduced_motion: true,
            ..OverlayModel::default()
        };
        model.bubble_text = "বাংলা live preview".to_string();
        model.languages = vec![
            LanguageOption {
                code: "bn".to_string(),
                label: "Bengali".to_string(),
                active: true,
                provider: "bn.tzf".to_string(),
            },
            LanguageOption {
                code: "en".to_string(),
                label: "English".to_string(),
                active: false,
                provider: "en-ru-uk.tzf".to_string(),
            },
        ];
        let (tx, rx) = std::sync::mpsc::channel::<OverlayEvent>();
        let handle = match spawn_overlay(placement, model.clone(), tx) {
            Ok(handle) => handle,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                emit(&format!(
                    "{{\"ok\":false,\"error\":\"overlay spawn failed: {}\"}}",
                    json_escape(&error)
                ));
                return ExitCode::FAILURE;
            }
        };
        let mut events: Vec<OverlayEvent> = Vec::new();
        let mut overlay_hwnd = HWND::default();
        let mic_x = mic_px.0.round() as i32;
        let mic_y = mic_px.1.round() as i32;
        let sample_x = (mic_px.0 + 13.0 * ppp).round() as i32;
        let sample_y = (mic_px.1 + 13.0 * ppp).round() as i32;
        let bubble_sample_x = mic_x;
        let bubble_sample_y = mic_y - (33.0 * ppp).round() as i32;
        let mut pixel_ok = false;
        let mut pixel_rgb = (0u8, 0u8, 0u8);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) {
            drain_overlay_events(&rx, &mut events);
            if overlay_hwnd.0.is_null()
                && let Ok(hwnd) = unsafe {
                    FindWindowW(
                        windows::core::w!("Voice2TypeOverlayHost"),
                        windows::core::w!("Voice2Type"),
                    )
                }
                && !hwnd.0.is_null()
            {
                overlay_hwnd = hwnd;
            }
            pixel_rgb = screen_pixel(sample_x, sample_y);
            if color_near(pixel_rgb, (96, 106, 120), 12) {
                pixel_ok = true;
                break;
            }
            thread::sleep(Duration::from_millis(60));
        }
        let bubble_pixel_rgb = screen_pixel(bubble_sample_x, bubble_sample_y);
        let bubble_pixel_ok = color_near(bubble_pixel_rgb, (28, 32, 40), 14);

        let ex_style = if overlay_hwnd.0.is_null() {
            0isize
        } else {
            unsafe { GetWindowLongPtrW(overlay_hwnd, GWL_EXSTYLE) }
        };
        let layered = (ex_style & WS_EX_LAYERED.0 as isize) != 0;
        let noactivate = (ex_style & WS_EX_NOACTIVATE.0 as isize) != 0;
        let toolwindow = (ex_style & WS_EX_TOOLWINDOW.0 as isize) != 0;
        let topmost = (ex_style & WS_EX_TOPMOST.0 as isize) != 0;
        let no_owner = if overlay_hwnd.0.is_null() {
            false
        } else {
            match unsafe { GetWindow(overlay_hwnd, GW_OWNER) } {
                Ok(owner) => owner.0.is_null(),
                Err(_) => true,
            }
        };
        let visible =
            !overlay_hwnd.0.is_null() && unsafe { IsWindowVisible(overlay_hwnd) }.as_bool();
        let styles_ok = !overlay_hwnd.0.is_null()
            && layered
            && noactivate
            && toolwindow
            && topmost
            && no_owner
            && visible;

        let fg_after_show = unsafe { GetForegroundWindow() } == spy_hwnd;
        let target_after_show = capture_target(Duration::from_millis(150));
        let focus_preserved_after_show = fg_after_show
            && target_after_show.hwnd == spy_hwnd.0 as isize
            && target_after_show.state == TargetState::Editable;

        let early_ctx = egui::Context::default();
        voice2type_ui::install_fonts(&early_ctx);
        let early_layout =
            voice2type_ui::overlay::compute_layout(&early_ctx, &model, mic_px, ppp, work);
        let early_bubble = early_layout
            .bubble
            .as_ref()
            .map(|bubble| bubble.rect.center())
            .unwrap_or(egui::pos2(0.0, 0.0));
        let early_bubble_x = (early_layout.window_x as f32 + early_bubble.x * ppp).round() as i32;
        let early_bubble_y = (early_layout.window_y as f32 + early_bubble.y * ppp).round() as i32;
        let count_click_lines = || {
            std::fs::read_to_string(log_path)
                .unwrap_or_default()
                .lines()
                .filter(|line| line.starts_with("click "))
                .count()
        };
        let early_before = count_click_lines();
        click_at(early_bubble_x, early_bubble_y, false);
        thread::sleep(Duration::from_millis(350));
        let early_after = count_click_lines();
        let early_bubble_passed = early_after > early_before;
        let fg_after_early_bubble = unsafe { GetForegroundWindow() } == spy_hwnd;
        let mut edit_rect = windows::Win32::Foundation::RECT::default();
        let _ = unsafe { GetWindowRect(edit, &mut edit_rect) };
        let mut hidden_model = model.clone();
        hidden_model.visible = false;
        handle.update(hidden_model);
        thread::sleep(Duration::from_millis(300));
        let hidden_before = count_click_lines();
        click_at(early_bubble_x, early_bubble_y, false);
        thread::sleep(Duration::from_millis(350));
        let hidden_overlay_click_logged = count_click_lines() > hidden_before;
        let fg_hidden = unsafe { GetForegroundWindow() } == spy_hwnd;
        let mut shown_model = model.clone();
        shown_model.visible = true;
        handle.update(shown_model);
        thread::sleep(Duration::from_millis(300));
        let _ = fg_hidden;

        drain_overlay_events(&rx, &mut events);
        click_at(mic_x, mic_y, true);
        thread::sleep(Duration::from_millis(300));
        drain_overlay_events(&rx, &mut events);
        let menu_opened = events
            .iter()
            .any(|event| matches!(event, OverlayEvent::MenuToggled(true)));

        let layout_ctx = egui::Context::default();
        voice2type_ui::install_fonts(&layout_ctx);
        let mut menu_model = model.clone();
        menu_model.menu_open = true;
        let menu_layout =
            voice2type_ui::overlay::compute_layout(&layout_ctx, &menu_model, mic_px, ppp, work);
        let language_center = menu_layout.menu_rows[0].rect.center();
        let language_row_x = (menu_layout.window_x as f32 + language_center.x * ppp).round() as i32;
        let language_row_y = (menu_layout.window_y as f32 + language_center.y * ppp).round() as i32;
        let mut submenu_model = menu_model.clone();
        submenu_model.language_submenu_open = true;
        let submenu_layout =
            voice2type_ui::overlay::compute_layout(&layout_ctx, &submenu_model, mic_px, ppp, work);
        let english_center = submenu_layout.submenu_rows[1].rect.center();
        let english_row_x =
            (submenu_layout.window_x as f32 + english_center.x * ppp).round() as i32;
        let english_row_y =
            (submenu_layout.window_y as f32 + english_center.y * ppp).round() as i32;
        click_at(language_row_x, language_row_y, false);
        thread::sleep(Duration::from_millis(250));
        click_at(english_row_x, english_row_y, false);
        thread::sleep(Duration::from_millis(300));
        let language_point_debug = format!(
            "lang=({language_row_x},{language_row_y}) en=({english_row_x},{english_row_y}) menu_window=({},{},{},{}) sub_window=({},{},{},{})",
            menu_layout.window_x,
            menu_layout.window_y,
            menu_layout.window_w,
            menu_layout.window_h,
            submenu_layout.window_x,
            submenu_layout.window_y,
            submenu_layout.window_w,
            submenu_layout.window_h
        );
        drain_overlay_events(&rx, &mut events);
        let language_selected = events
            .iter()
            .any(|event| matches!(event, OverlayEvent::SelectLanguage(code) if code == "en"));
        let menu_closed_after_select = events
            .iter()
            .filter(|event| matches!(event, OverlayEvent::MenuToggled(false)))
            .count()
            >= 1;
        let fg_after_menu = unsafe { GetForegroundWindow() } == spy_hwnd;

        let count_clicks = |path: &str| {
            std::fs::read_to_string(path)
                .unwrap_or_default()
                .lines()
                .filter(|line| line.starts_with("click "))
                .count()
        };
        let direct_x = spy_rect.left + 24;
        let direct_y = spy_rect.bottom - 24;
        let clicks_before_direct = count_clicks(log_path);
        click_at(direct_x, direct_y, false);
        thread::sleep(Duration::from_millis(300));
        let direct_click_logged = count_clicks(log_path) > clicks_before_direct;
        let fg_after_direct = unsafe { GetForegroundWindow() } == spy_hwnd;
        let clicks_before = count_clicks(log_path);
        let base_layout =
            voice2type_ui::overlay::compute_layout(&layout_ctx, &model, mic_px, ppp, work);
        let bubble_point = base_layout
            .bubble
            .as_ref()
            .map(|bubble| bubble.rect.center())
            .unwrap_or(egui::pos2(0.0, 0.0));
        let bubble_click_x = (base_layout.window_x as f32 + bubble_point.x * ppp).round() as i32;
        let bubble_click_y = (base_layout.window_y as f32 + bubble_point.y * ppp).round() as i32;
        click_at(bubble_click_x, bubble_click_y, false);
        thread::sleep(Duration::from_millis(300));
        let log_after_bubble = std::fs::read_to_string(log_path).unwrap_or_default();
        let clicks_after = log_after_bubble
            .lines()
            .filter(|line| line.starts_with("click "))
            .count();
        let bubble_click_passed_through = clicks_after > clicks_before;
        let fg_after_bubble = unsafe { GetForegroundWindow() } == spy_hwnd;

        let mut rect_before = windows::Win32::Foundation::RECT::default();
        let _ = unsafe { GetWindowRect(overlay_hwnd, &mut rect_before) };
        let _ = unsafe { SetCursorPos(mic_x, mic_y) };
        thread::sleep(Duration::from_millis(70));
        send(&[mouse_input(MOUSEEVENTF_LEFTDOWN)]);
        thread::sleep(Duration::from_millis(60));
        for step in 1..=8 {
            let _ = unsafe { SetCursorPos(mic_x + step * 10, mic_y + step * 5) };
            thread::sleep(Duration::from_millis(25));
        }
        send(&[mouse_input(MOUSEEVENTF_LEFTUP)]);
        thread::sleep(Duration::from_millis(350));
        drain_overlay_events(&rx, &mut events);
        let drag_center = events.iter().rev().find_map(|event| match event {
            OverlayEvent::DragCommitted { mic_center_px } => Some(*mic_center_px),
            _ => None,
        });
        let expected_center = (mic_px.0 + 80.0, mic_px.1 + 40.0);
        let drag_committed = drag_center
            .map(|center| {
                (center.0 - expected_center.0).abs() <= 3.0
                    && (center.1 - expected_center.1).abs() <= 3.0
            })
            .unwrap_or(false);
        let mut rect_after = windows::Win32::Foundation::RECT::default();
        let _ = unsafe { GetWindowRect(overlay_hwnd, &mut rect_after) };
        let window_moved_px = rect_after.left - rect_before.left;
        let window_moved = (window_moved_px - 80).abs() <= 3;
        let fg_after_drag = unsafe { GetForegroundWindow() } == spy_hwnd;

        let new_mic_x = mic_x + 80;
        let new_mic_y = mic_y + 40;
        click_at(new_mic_x, new_mic_y, false);
        thread::sleep(Duration::from_millis(300));
        drain_overlay_events(&rx, &mut events);
        let left_click_event = events
            .iter()
            .any(|event| matches!(event, OverlayEvent::LeftClick));
        let fg_after_click = unsafe { GetForegroundWindow() } == spy_hwnd;
        let target_after = capture_target(Duration::from_millis(150));
        let focus_preserved_final = fg_after_click
            && target_after.hwnd == spy_hwnd.0 as isize
            && target_after.state == TargetState::Editable;

        drain_overlay_events(&rx, &mut events);
        let render_errors: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                OverlayEvent::RenderError(message) => Some(message.clone()),
                _ => None,
            })
            .collect();
        handle.shutdown();
        let _ = child.kill();
        let _ = child.wait();
        thread::sleep(Duration::from_millis(150));

        let spy_log = std::fs::read_to_string(log_path).unwrap_or_default();
        let spy_id = spy_hwnd.0 as isize;
        let foreground_lines: Vec<&str> = spy_log
            .lines()
            .filter(|line| line.starts_with("foreground "))
            .collect();
        let spy_prefix = format!("foreground {spy_id} ");
        let foreground_never_changed = foreground_lines
            .iter()
            .any(|line| line.starts_with(&spy_prefix))
            && foreground_lines
                .iter()
                .skip_while(|line| !line.starts_with(&spy_prefix))
                .all(|line| line.starts_with(&spy_prefix));
        let overlay_still_present = match unsafe {
            FindWindowW(
                windows::core::w!("Voice2TypeOverlayHost"),
                windows::core::w!("Voice2Type"),
            )
        } {
            Ok(hwnd) => !hwnd.0.is_null(),
            Err(_) => false,
        };

        let ok = styles_ok
            && pixel_ok
            && bubble_pixel_ok
            && focus_preserved_after_show
            && early_bubble_passed
            && fg_after_early_bubble
            && menu_opened
            && language_selected
            && menu_closed_after_select
            && fg_after_menu
            && direct_click_logged
            && fg_after_direct
            && bubble_click_passed_through
            && fg_after_bubble
            && drag_committed
            && window_moved
            && fg_after_drag
            && left_click_event
            && focus_preserved_final
            && foreground_never_changed
            && render_errors.is_empty()
            && !overlay_still_present;

        emit(&format!(
            "{{\"ok\":{ok},\"overlay_created\":{},\"styles_ok\":{styles_ok},\"layered\":{layered},\"noactivate\":{noactivate},\"toolwindow\":{toolwindow},\"topmost\":{topmost},\"no_owner\":{no_owner},\"visible\":{visible},\"pixel_ok\":{pixel_ok},\"pixel_rgb\":[{},{},{}],\"bubble_pixel_ok\":{bubble_pixel_ok},\"bubble_pixel_rgb\":[{},{},{}],\"render_errors\":{},\"foreground_after_show_ok\":{fg_after_show},\"focus_preserved_after_show\":{focus_preserved_after_show},\"early_bubble_passed\":{early_bubble_passed},\"fg_after_early_bubble\":{fg_after_early_bubble},\"early_bubble_point\":\"({early_bubble_x},{early_bubble_y})\",\"edit_rect\":\"({},{},{},{})\",\"hidden_overlay_click_logged\":{hidden_overlay_click_logged},\"focus_preserved_final\":{focus_preserved_final},\"menu_opened\":{menu_opened},\"language_selected\":{language_selected},\"menu_closed_after_select\":{menu_closed_after_select},\"foreground_after_menu_ok\":{fg_after_menu},\"bubble_click_passed_through\":{bubble_click_passed_through},\"foreground_after_bubble_ok\":{fg_after_bubble},\"direct_click_logged\":{direct_click_logged},\"foreground_after_direct_ok\":{fg_after_direct},\"clicks_before_bubble\":{clicks_before},\"clicks_after_bubble\":{clicks_after},\"spy_rect\":\"({},{},{},{})\",\"direct_point\":\"({direct_x},{direct_y})\",\"drag_committed\":{drag_committed},\"window_moved_px\":{window_moved_px},\"window_moved\":{window_moved},\"foreground_after_drag_ok\":{fg_after_drag},\"left_click_event\":{left_click_event},\"foreground_never_changed\":{foreground_never_changed},\"foreground_log_lines\":{},\"overlay_gone_after_shutdown\":{},\"dpi_scale\":{ppp},\"mic_center_px\":[{:.1},{:.1}],\"debug\":\"{}\",\"events\":\"{}\",\"spy_log\":\"{}\"}}",
            !overlay_hwnd.0.is_null(),
            pixel_rgb.0,
            pixel_rgb.1,
            pixel_rgb.2,
            bubble_pixel_rgb.0,
            bubble_pixel_rgb.1,
            bubble_pixel_rgb.2,
            render_errors.len(),
            edit_rect.left,
            edit_rect.top,
            edit_rect.right,
            edit_rect.bottom,
            spy_rect.left,
            spy_rect.top,
            spy_rect.right,
            spy_rect.bottom,
            foreground_lines.len(),
            !overlay_still_present,
            mic_px.0,
            mic_px.1,
            json_escape(&format!(
                "{language_point_debug} bubble=({bubble_click_x},{bubble_click_y})"
            )),
            json_escape(&format!("{events:?}")),
            json_escape(&spy_log)
        ));
        if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    pub fn run_target_info() -> ExitCode {
        let target = capture_target(Duration::from_millis(250));
        emit(&format!(
            "{{\"state\":\"{:?}\",\"class\":\"{}\",\"exe\":\"{}\",\"title\":\"{}\",\"detail\":\"{}\",\"control_type\":{:?}}}",
            target.state,
            json_escape(&target.class_name),
            json_escape(&target.exe_name),
            json_escape(&target.title),
            json_escape(&target.detail),
            target.control_type
        ));
        ExitCode::SUCCESS
    }
}

#[cfg(target_os = "windows")]
fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let command = args.get(1).map(String::as_str).unwrap_or("help");
    let value = |name: &str| -> Option<String> {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|index| args.get(index + 1).cloned())
    };
    match command {
        "spy-target" => {
            let title = value("--title").unwrap_or_else(|| "V2T Spy Target".to_string());
            let log = value("--log").unwrap_or_else(|| "spy.log".to_string());
            win_probe::run_spy_target(&title, &log)
        }
        "hotkey" => win_probe::run_hotkey_probe(),
        "clipboard-insert" => {
            let spy = value("--spy").unwrap_or_default();
            let text = value("--text-file").unwrap_or_default();
            let custom = value("--custom").unwrap_or_else(|| "Voice2TypeProbeCustom".to_string());
            let mode = value("--mode").unwrap_or_else(|| "auto".to_string());
            let log = value("--log").unwrap_or_else(|| "spy.log".to_string());
            win_probe::run_clipboard_insert(&spy, &text, &custom, &mode, &log)
        }
        "overlay-focus" => {
            let spy = value("--spy").unwrap_or_default();
            let log = value("--log").unwrap_or_else(|| "spy.log".to_string());
            win_probe::run_overlay_probe(&spy, &log)
        }
        "target-info" => win_probe::run_target_info(),
        _ => {
            println!("voice2type-platform-probe spy-target --title T --log L");
            println!("voice2type-platform-probe hotkey");
            println!(
                "voice2type-platform-probe clipboard-insert --spy PATH --text-file FILE --mode auto|clipboard|direct --log L"
            );
            println!("voice2type-platform-probe overlay-focus --spy PATH --log L");
            println!("voice2type-platform-probe target-info");
            ExitCode::SUCCESS
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn main() -> ExitCode {
    eprintln!("platform probe command is not available on this platform");
    ExitCode::FAILURE
}
