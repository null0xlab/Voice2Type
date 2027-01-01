use std::time::Duration;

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
            detail: "no target window was captured".to_string(),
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

pub fn probe_focused_element(_timeout: Duration) -> Option<FocusInfo> {
    None
}

pub fn focused_password(_timeout: Duration) -> Option<bool> {
    None
}

pub fn classify_control_type(control_type: u32) -> TargetState {
    match control_type {
        50000 | 50002 | 50005 | 50006 | 50007 | 50011 | 50012 | 50013 | 50014 | 50015 | 50019
        | 50022 | 50024 | 50027 | 50031 | 50035 | 50037 | 50038 => TargetState::NonEditable,
        50004 | 50030 | 50003 | 50016 => TargetState::Editable,
        _ => TargetState::Unknown,
    }
}

pub fn process_exe_name(_pid: u32) -> String {
    String::new()
}

pub fn capture_target(_uia_timeout: Duration) -> TargetSnapshot {
    TargetSnapshot {
        hwnd: 0,
        pid: 0,
        thread_id: 0,
        exe_name: String::new(),
        class_name: String::new(),
        title: String::new(),
        rect: [0; 4],
        state: TargetState::Unknown,
        control_type: None,
        control_identity: String::new(),
        detail: "accessibility probe unavailable on macOS".to_string(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecheckResult {
    pub valid: bool,
    pub state: TargetState,
    pub detail: String,
}

pub fn recheck_target(snapshot: &TargetSnapshot, _uia_timeout: Duration) -> RecheckResult {
    RecheckResult {
        valid: true,
        state: snapshot.state,
        detail: "target verification unavailable on macOS".to_string(),
    }
}

pub fn current_process_elevated() -> bool {
    false
}

pub fn process_elevated(_pid: u32) -> Option<bool> {
    None
}

pub fn target_requires_elevation(_pid: u32) -> bool {
    false
}
