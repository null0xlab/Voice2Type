use std::path::Path;

use auto_launch::AutoLaunchBuilder;

use crate::error::PlatformError;

pub struct Autostart {
    launcher: auto_launch::AutoLaunch,
}

impl Autostart {
    pub fn new(app_path: &Path) -> Result<Self, PlatformError> {
        let path = app_path.to_str().ok_or_else(|| {
            PlatformError::message(
                "autostart: the executable path is not valid UTF-8 and cannot be registered",
            )
        })?;
        let launcher = AutoLaunchBuilder::new()
            .set_app_name("Voice2Type")
            .set_app_path(path)
            .set_args(&["--autostart"])
            .build()
            .map_err(|error| PlatformError::os("autostart", error))?;
        Ok(Self { launcher })
    }

    pub fn enable(&self) -> Result<(), PlatformError> {
        self.launcher
            .enable()
            .map_err(|error| PlatformError::os("enable autostart", error))
    }

    pub fn disable(&self) -> Result<(), PlatformError> {
        self.launcher
            .disable()
            .map_err(|error| PlatformError::os("disable autostart", error))
    }

    pub fn is_enabled(&self) -> Result<bool, PlatformError> {
        self.launcher
            .is_enabled()
            .map_err(|error| PlatformError::os("query autostart", error))
    }
}
