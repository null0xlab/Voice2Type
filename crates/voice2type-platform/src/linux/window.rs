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

fn fallback_monitor() -> MonitorArea {
    MonitorArea {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        work_left: 0,
        work_top: 0,
        work_right: 1920,
        work_bottom: 1080,
        dpi: 96,
    }
}

pub fn enable_per_monitor_dpi_awareness() {}

pub fn cursor_position() -> (i32, i32) {
    (0, 0)
}

pub fn monitor_for_point(_x: i32, _y: i32) -> MonitorArea {
    fallback_monitor()
}

pub fn monitor_areas() -> Vec<MonitorArea> {
    vec![fallback_monitor()]
}
