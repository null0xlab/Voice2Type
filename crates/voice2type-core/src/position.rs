use crate::config::{MicPosition, MicSize};

pub const MIC_EDGE_MARGIN: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl WorkArea {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn contains_point(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
}

pub fn clamp_opacity(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.3, 1.0)
    } else {
        1.0
    }
}

pub fn default_center(area: WorkArea, size_px: f32) -> (f32, f32) {
    let half = size_px / 2.0;
    (
        area.right() - MIC_EDGE_MARGIN - half,
        area.bottom() - MIC_EDGE_MARGIN - half,
    )
}

pub fn clamp_center(center: (f32, f32), size_px: f32, area: WorkArea) -> (f32, f32) {
    if area.width <= 0.0 || area.height <= 0.0 {
        return (area.x + area.width / 2.0, area.y + area.height / 2.0);
    }
    let half = size_px / 2.0;
    let min_x = area.x + half.min(area.width / 2.0);
    let max_x = area.right() - half.min(area.width / 2.0);
    let min_y = area.y + half.min(area.height / 2.0);
    let max_y = area.bottom() - half.min(area.height / 2.0);
    let x = if min_x <= max_x {
        center.0.clamp(min_x, max_x)
    } else {
        area.x + area.width / 2.0
    };
    let y = if min_y <= max_y {
        center.1.clamp(min_y, max_y)
    } else {
        area.y + area.height / 2.0
    };
    (x, y)
}

pub fn resolve_center(
    saved: Option<&MicPosition>,
    work_areas: &[(String, WorkArea)],
    primary_area: WorkArea,
    size: MicSize,
) -> (f32, f32) {
    let size_px = size.logical_px();
    if let Some(position) = saved {
        let area = work_areas
            .iter()
            .find(|(display, _)| display == &position.display)
            .map(|(_, area)| *area)
            .unwrap_or(primary_area);
        clamp_center((position.x, position.y), size_px, area)
    } else {
        default_center(primary_area, size_px)
    }
}

pub fn save_position(center: (f32, f32), display: impl Into<String>) -> MicPosition {
    MicPosition {
        display: display.into(),
        x: center.0,
        y: center.1,
    }
}

pub fn size_to_index(size: MicSize) -> usize {
    match size {
        MicSize::Small => 0,
        MicSize::Medium => 1,
        MicSize::Large => 2,
    }
}

pub fn index_to_size(index: usize) -> MicSize {
    match index {
        0 => MicSize::Small,
        2 => MicSize::Large,
        _ => MicSize::Medium,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary() -> WorkArea {
        WorkArea::new(0.0, 0.0, 1920.0, 1040.0)
    }

    #[test]
    fn default_is_bottom_right_with_24px_margin() {
        let (x, y) = default_center(primary(), 40.0);
        assert_eq!(x, 1920.0 - 24.0 - 20.0);
        assert_eq!(y, 1040.0 - 24.0 - 20.0);
    }

    #[test]
    fn clamp_keeps_circle_fully_in_work_area() {
        let area = WorkArea::new(100.0, 50.0, 800.0, 600.0);
        assert_eq!(clamp_center((-500.0, 9000.0), 40.0, area), (120.0, 630.0));
        assert_eq!(clamp_center((450.0, 300.0), 40.0, area), (450.0, 300.0));
        assert_eq!(clamp_center((-500.0, 9000.0), 52.0, area), (126.0, 624.0));
    }

    #[test]
    fn tiny_work_area_centers_the_circle() {
        let area = WorkArea::new(0.0, 0.0, 20.0, 10.0);
        assert_eq!(clamp_center((999.0, -999.0), 40.0, area), (10.0, 5.0));
    }

    #[test]
    fn removed_display_is_clamped_into_primary() {
        let saved = MicPosition {
            display: "GONE".to_string(),
            x: 99999.0,
            y: 99999.0,
        };
        let (x, y) = resolve_center(Some(&saved), &[], primary(), MicSize::Medium);
        assert_eq!((x, y), (1900.0, 1020.0));
    }

    #[test]
    fn saved_position_uses_matching_display_work_area() {
        let saved = MicPosition {
            display: "DISPLAY2".to_string(),
            x: -1.0,
            y: 100.0,
        };
        let areas = vec![(
            "DISPLAY2".to_string(),
            WorkArea::new(-1280.0, 0.0, 1280.0, 984.0),
        )];
        let (x, y) = resolve_center(Some(&saved), &areas, primary(), MicSize::Large);
        assert_eq!((x, y), (-26.0, 100.0));
    }

    #[test]
    fn size_change_keeps_saved_center_inside_area() {
        let saved = MicPosition {
            display: "P".to_string(),
            x: 1900.0,
            y: 1020.0,
        };
        let areas = vec![("P".to_string(), primary())];
        assert_eq!(
            resolve_center(Some(&saved), &areas, primary(), MicSize::Small),
            (1900.0, 1020.0)
        );
        assert_eq!(
            resolve_center(Some(&saved), &areas, primary(), MicSize::Large),
            (1894.0, 1014.0)
        );
    }

    #[test]
    fn opacity_range_is_30_to_100_percent() {
        assert_eq!(clamp_opacity(0.0), 0.3);
        assert_eq!(clamp_opacity(0.3), 0.3);
        assert_eq!(clamp_opacity(0.75), 0.75);
        assert_eq!(clamp_opacity(2.0), 1.0);
        assert_eq!(clamp_opacity(f32::NAN), 1.0);
    }

    #[test]
    fn size_mapping_roundtrips() {
        for size in [MicSize::Small, MicSize::Medium, MicSize::Large] {
            assert_eq!(index_to_size(size_to_index(size)), size);
        }
        assert_eq!(MicSize::Small.logical_px(), 32.0);
        assert_eq!(MicSize::Medium.logical_px(), 40.0);
        assert_eq!(MicSize::Large.logical_px(), 52.0);
    }

    #[test]
    fn work_area_contains_point() {
        let area = primary();
        assert!(area.contains_point(0.0, 0.0));
        assert!(!area.contains_point(1920.0, 0.0));
        assert!(!area.contains_point(-1.0, 0.0));
    }
}
