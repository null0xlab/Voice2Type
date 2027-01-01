use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, GetDpiForWindow,
    MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
use windows::core::BOOL;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorArea {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub work_left: i32,
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
    pub dpi: u32,
}

impl MonitorArea {
    pub fn work_area(&self) -> voice2type_core::position::WorkArea {
        voice2type_core::position::WorkArea::new(
            self.work_left as f32,
            self.work_top as f32,
            (self.work_right - self.work_left) as f32,
            (self.work_bottom - self.work_top) as f32,
        )
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    pub fn dpi_scale(&self) -> f32 {
        if self.dpi == 0 {
            1.0
        } else {
            self.dpi as f32 / 96.0
        }
    }
}

pub fn enable_per_monitor_dpi_awareness() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn cursor_position() -> (i32, i32) {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

fn monitor_to_area(monitor: HMONITOR) -> Option<MonitorArea> {
    if monitor.0.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    Some(MonitorArea {
        x: info.rcMonitor.left,
        y: info.rcMonitor.top,
        width: info.rcMonitor.right - info.rcMonitor.left,
        height: info.rcMonitor.bottom - info.rcMonitor.top,
        work_left: info.rcWork.left,
        work_top: info.rcWork.top,
        work_right: info.rcWork.right,
        work_bottom: info.rcWork.bottom,
        dpi: if dpi_x == 0 { 96 } else { dpi_x },
    })
}

pub fn monitor_for_point(x: i32, y: i32) -> MonitorArea {
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    monitor_to_area(monitor).unwrap_or(MonitorArea {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        work_left: 0,
        work_top: 0,
        work_right: 1920,
        work_bottom: 1080,
        dpi: 96,
    })
}

pub fn monitor_areas() -> Vec<MonitorArea> {
    struct Collector(Vec<MonitorArea>);
    unsafe extern "system" fn callback(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let collector = unsafe { &mut *(lparam.0 as *mut Collector) };
        if let Some(area) = monitor_to_area(monitor) {
            collector.0.push(area);
        }
        BOOL(1)
    }
    let mut collector = Collector(Vec::new());
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM(&mut collector as *mut Collector as isize),
        );
    }
    collector.0
}

pub fn monitor_for_window(hwnd: HWND) -> MonitorArea {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    monitor_to_area(monitor).unwrap_or(MonitorArea {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        work_left: 0,
        work_top: 0,
        work_right: 1920,
        work_bottom: 1080,
        dpi: 96,
    })
}

pub fn outer_window_rect(hwnd: HWND) -> Option<[i32; 4]> {
    let mut rect = windows::Win32::Foundation::RECT::default();
    if unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rect) }.is_err() {
        return None;
    }
    Some([rect.left, rect.top, rect.right, rect.bottom])
}

pub fn window_dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}
