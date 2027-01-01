use crate::error::PlatformError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    Locked,
    Unlocked,
    Suspended,
    Resumed,
    DeviceChanged,
    SessionEnding,
}

pub struct SystemWatcher {
    _private: (),
}

impl SystemWatcher {
    pub fn start(_callback: impl Fn(SystemEvent) + Send + 'static) -> Result<Self, PlatformError> {
        Ok(Self { _private: () })
    }
}
