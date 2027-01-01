use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetState {
    Editable,
    Unknown,
    NonEditable,
    Password,
    None,
}

impl TargetState {
    pub fn blocks_dictation(self) -> bool {
        matches!(self, Self::NonEditable | Self::Password | Self::None)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetSnapshot {
    pub hwnd: isize,
    pub pid: u32,
    pub thread_id: u32,
    pub exe_name: String,
    pub class_name: String,
    pub title: String,
    pub rect: [i32; 4],
    pub state: TargetState,
    pub control_type: Option<u32>,
    pub control_identity: String,
    pub detail: String,
}

impl TargetSnapshot {
    pub fn none() -> Self {
        Self {
            hwnd: 0,
            pid: 0,
            thread_id: 0,
            exe_name: String::new(),
            class_name: String::new(),
            title: String::new(),
            rect: [0; 4],
            state: TargetState::None,
            control_type: None,
            control_identity: String::new(),
            detail: "no foreground window".to_string(),
        }
    }

    pub fn is_known_editable(&self) -> bool {
        self.state == TargetState::Editable
    }
}

#[derive(Clone, Debug)]
pub struct FocusInfo {
    pub is_password: bool,
    pub control_type: u32,
    pub class_name: String,
    pub automation_id: String,
    pub name: String,
    pub native_hwnd: isize,
    pub process_id: u32,
}

impl FocusInfo {
    pub fn identity(&self) -> String {
        format!(
            "{}:{}:{}:{}:{}",
            self.process_id,
            self.control_type,
            self.class_name,
            self.automation_id,
            self.native_hwnd
        )
    }
}

struct UiaRequest {
    reply: Sender<Option<FocusInfo>>,
}

struct UiaClient {
    sender: Mutex<Sender<UiaRequest>>,
}

static UIA_CLIENT: OnceLock<Option<UiaClient>> = OnceLock::new();

impl UiaClient {
    fn global() -> Option<&'static UiaClient> {
        UIA_CLIENT
            .get_or_init(|| {
                let (sender, receiver) = mpsc::channel::<UiaRequest>();
                let (ready_sender, ready_receiver) = mpsc::channel::<bool>();
                let spawned = thread::Builder::new()
                    .name("voice2type-uia".to_string())
                    .spawn(move || uia_worker(receiver, ready_sender));
                match spawned {
                    Ok(_) => match ready_receiver.recv_timeout(Duration::from_secs(2)) {
                        Ok(true) => Some(UiaClient {
                            sender: Mutex::new(sender),
                        }),
                        _ => None,
                    },
                    Err(_) => None,
                }
            })
            .as_ref()
    }

    fn probe(&self, timeout: Duration) -> Option<FocusInfo> {
        let (reply_sender, reply_receiver) = mpsc::channel::<Option<FocusInfo>>();
        {
            let sender = self.sender.lock().ok()?;
            sender
                .send(UiaRequest {
                    reply: reply_sender,
                })
                .ok()?;
        }
        match reply_receiver.recv_timeout(timeout) {
            Ok(info) => info,
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => None,
        }
    }
}

fn uia_worker(receiver: Receiver<UiaRequest>, ready: Sender<bool>) {
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if initialized.is_err() {
        let _ = ready.send(false);
        return;
    }
    let automation: Result<IUIAutomation, _> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) };
    let automation = match automation {
        Ok(automation) => automation,
        Err(_) => {
            let _ = ready.send(false);
            return;
        }
    };
    let _ = ready.send(true);
    while let Ok(request) = receiver.recv() {
        let info = probe_focused(&automation);
        let _ = request.reply.send(info);
    }
}

fn probe_focused(automation: &IUIAutomation) -> Option<FocusInfo> {
    let element = unsafe { automation.GetFocusedElement() }.ok()?;
    let is_password = unsafe { element.CurrentIsPassword() }
        .map(|value| value.as_bool())
        .unwrap_or(false);
    let control_type = unsafe { element.CurrentControlType() }
        .map(|value| value.0 as u32)
        .unwrap_or(0);
    let class_name = unsafe { element.CurrentClassName() }
        .map(|value| value.display().to_string())
        .unwrap_or_default();
    let automation_id = unsafe { element.CurrentAutomationId() }
        .map(|value| value.display().to_string())
        .unwrap_or_default();
    let name = unsafe { element.CurrentName() }
        .map(|value| value.display().to_string())
        .unwrap_or_default();
    let native_hwnd = unsafe { element.CurrentNativeWindowHandle() }
        .map(|value| value.0 as isize)
        .unwrap_or(0);
    let process_id = unsafe { element.CurrentProcessId() }
        .map(|value| value as u32)
        .unwrap_or(0);
    Some(FocusInfo {
        is_password,
        control_type,
        class_name,
        automation_id,
        name,
        native_hwnd,
        process_id,
    })
}

pub fn probe_focused_element(timeout: Duration) -> Option<FocusInfo> {
    UiaClient::global()?.probe(timeout)
}

pub fn focused_password(timeout: Duration) -> Option<bool> {
    probe_focused_element(timeout).map(|info| info.is_password)
}

pub fn classify_control_type(control_type: u32) -> TargetState {
    match control_type {
        50000 | 50002 | 50005 | 50006 | 50007 | 50011 | 50012 | 50013 | 50014 | 50015 | 50019
        | 50022 | 50024 | 50027 | 50031 | 50035 | 50037 | 50038 => TargetState::NonEditable,
        50004 | 50030 | 50003 | 50016 => TargetState::Editable,
        _ => TargetState::Unknown,
    }
}

fn shell_class_is_non_editable(class_name: &str, exe_name: &str) -> bool {
    matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "DV2ControlHost"
            | "ForegroundStaging"
            | "NotifyIconOverflowWindow"
            | "TaskListThumbnailWnd"
            | "MultitaskingViewFrame"
            | "XamlExplorerHostIslandWindow"
            | "Windows.UI.Core.CoreWindow"
    ) || (class_name == "SysListView32" && exe_name.eq_ignore_ascii_case("explorer.exe"))
}

fn window_text(hwnd: HWND) -> String {
    let length = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let written = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if written <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..written as usize])
}

fn class_name_of(hwnd: HWND) -> String {
    let mut buffer = vec![0u16; 256];
    let written = unsafe { GetClassNameW(hwnd, &mut buffer) };
    if written <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..written as usize])
}

pub fn process_exe_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    let handle = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(handle) => handle,
        Err(_) => return String::new(),
    };
    let mut buffer = vec![0u16; 1024];
    let mut length = buffer.len() as u32;
    let result = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    let _ = unsafe { CloseHandle(handle) };
    if result.is_err() {
        return String::new();
    }
    let full = String::from_utf16_lossy(&buffer[..length as usize]);
    full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string()
}

pub fn capture_target(uia_timeout: Duration) -> TargetSnapshot {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return TargetSnapshot::none();
    }
    let mut pid = 0u32;
    let thread_id = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let class_name = class_name_of(hwnd);
    let title = window_text(hwnd);
    let exe_name = process_exe_name(pid);
    let mut rect = windows::Win32::Foundation::RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut rect) };
    let mut snapshot = TargetSnapshot {
        hwnd: hwnd.0 as isize,
        pid,
        thread_id,
        exe_name,
        class_name,
        title,
        rect: [rect.left, rect.top, rect.right, rect.bottom],
        state: TargetState::Unknown,
        control_type: None,
        control_identity: String::new(),
        detail: String::new(),
    };
    if shell_class_is_non_editable(&snapshot.class_name, &snapshot.exe_name) {
        snapshot.state = TargetState::NonEditable;
        snapshot.detail = "the focused window is a shell surface".to_string();
        return snapshot;
    }
    match probe_focused_element(uia_timeout) {
        Some(info) => {
            snapshot.control_type = Some(info.control_type);
            snapshot.control_identity = info.identity();
            if info.is_password {
                snapshot.state = TargetState::Password;
                snapshot.detail = "password field".to_string();
            } else {
                snapshot.state = classify_control_type(info.control_type);
                snapshot.detail = format!(
                    "control type {} ({})",
                    info.control_type,
                    if info.name.is_empty() {
                        info.class_name.as_str()
                    } else {
                        info.name.as_str()
                    }
                );
            }
        }
        None => {
            snapshot.state = TargetState::Unknown;
            snapshot.detail = "accessibility probe unavailable".to_string();
        }
    }
    snapshot
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecheckResult {
    pub valid: bool,
    pub state: TargetState,
    pub detail: String,
}

pub fn recheck_target(snapshot: &TargetSnapshot, uia_timeout: Duration) -> RecheckResult {
    if snapshot.hwnd == 0 {
        return RecheckResult {
            valid: false,
            state: TargetState::None,
            detail: "no target window was captured".to_string(),
        };
    }
    let current = unsafe { GetForegroundWindow() };
    if current.0 as isize != snapshot.hwnd {
        return RecheckResult {
            valid: false,
            state: TargetState::None,
            detail: "focus moved to another window".to_string(),
        };
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(current, Some(&mut pid)) };
    if pid != snapshot.pid {
        return RecheckResult {
            valid: false,
            state: TargetState::None,
            detail: "the target process changed".to_string(),
        };
    }
    if snapshot.state == TargetState::NonEditable {
        return RecheckResult {
            valid: false,
            state: TargetState::NonEditable,
            detail: "the target is not an editable surface".to_string(),
        };
    }
    if let Some(info) = probe_focused_element(uia_timeout) {
        if info.is_password {
            return RecheckResult {
                valid: false,
                state: TargetState::Password,
                detail: "password field focused".to_string(),
            };
        }
        let state = classify_control_type(info.control_type);
        if state == TargetState::NonEditable {
            return RecheckResult {
                valid: false,
                state,
                detail: "the focused control is not editable".to_string(),
            };
        }
        let identity = info.identity();
        if !snapshot.control_identity.is_empty() && identity != snapshot.control_identity {
            return RecheckResult {
                valid: false,
                state,
                detail: "the focused control changed".to_string(),
            };
        }
        return RecheckResult {
            valid: true,
            state,
            detail: "target unchanged".to_string(),
        };
    }
    RecheckResult {
        valid: true,
        state: TargetState::Unknown,
        detail: "accessibility probe unavailable".to_string(),
    }
}

fn token_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0u32;
    let result = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut std::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    let _ = unsafe { CloseHandle(token) };
    result.ok()?;
    Some(elevation.TokenIsElevated != 0)
}

pub fn current_process_elevated() -> bool {
    token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false)
}

pub fn process_elevated(pid: u32) -> Option<bool> {
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let result = token_elevated(handle);
    let _ = unsafe { CloseHandle(handle) };
    result
}

pub fn target_requires_elevation(pid: u32) -> bool {
    process_elevated(pid) == Some(true) && !current_process_elevated()
}
