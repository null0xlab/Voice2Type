use std::sync::mpsc::{Sender, channel};

use voice2type_core::position::WorkArea;
use voice2type_ui::overlay::OverlayModel;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayPlacement {
    pub mic_center_px: (f32, f32),
    pub ppp: f32,
    pub work_area: WorkArea,
}

impl OverlayPlacement {
    pub fn from_monitor(center_logical: (f32, f32), ppp: f32, work_area: WorkArea) -> Self {
        let scale = if ppp.is_finite() && ppp > 0.25 {
            ppp
        } else {
            1.0
        };
        Self {
            mic_center_px: (center_logical.0 * scale, center_logical.1 * scale),
            ppp: scale,
            work_area,
        }
    }
}

#[derive(Debug)]
pub enum OverlayCommand {
    Update(Box<OverlayModel>),
    SetPlacement(OverlayPlacement),
    Shutdown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OverlayEvent {
    LeftClick,
    DragCommitted { mic_center_px: (f32, f32) },
    MenuToggled(bool),
    SelectLanguage(String),
    PauseResume,
    HideMic,
    OpenSettings,
    Quit,
    RenderError(String),
}

pub struct OverlayHandle {
    _private: (),
}

impl OverlayHandle {
    pub fn update(&self, _model: OverlayModel) {}

    pub fn set_placement(&self, _placement: OverlayPlacement) {}

    pub fn shutdown(self) {}
}

pub fn spawn_overlay(
    _placement: OverlayPlacement,
    _model: OverlayModel,
    _events: Sender<OverlayEvent>,
) -> Result<OverlayHandle, String> {
    let (_tx, _rx) = channel::<OverlayCommand>();
    Err("the floating microphone overlay is not implemented on Linux yet".to_string())
}
