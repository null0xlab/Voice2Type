use std::f32::consts::PI;

use crate::theme::{LIGHT, MicState, Palette};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
    },
    Capsule {
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        w: f32,
    },
    RoundRect {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
    },
    Arc {
        cx: f32,
        cy: f32,
        r: f32,
        w: f32,
        a0: f32,
        a1: f32,
    },
}

impl Shape {
    fn sdf(&self, x: f32, y: f32) -> f32 {
        match *self {
            Shape::Circle { cx, cy, r } => ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r,
            Shape::Capsule { ax, ay, bx, by, w } => {
                segment_distance(x, y, ax, ay, bx, by) - w * 0.5
            }
            Shape::RoundRect { x0, y0, x1, y1, r } => {
                let cx = (x0 + x1) * 0.5;
                let cy = (y0 + y1) * 0.5;
                let hx = (x1 - x0) * 0.5 - r;
                let hy = (y1 - y0) * 0.5 - r;
                let dx = (x - cx).abs() - hx;
                let dy = (y - cy).abs() - hy;
                let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
                let inside = dx.max(dy).min(0.0);
                outside + inside - r
            }
            Shape::Arc {
                cx,
                cy,
                r,
                w,
                a0,
                a1,
            } => {
                let dx = x - cx;
                let dy = y - cy;
                let distance = (dx * dx + dy * dy).sqrt();
                let mut angle = dy.atan2(dx);
                while angle < 0.0 {
                    angle += 2.0 * PI;
                }
                while angle >= 2.0 * PI {
                    angle -= 2.0 * PI;
                }
                let start = a0.rem_euclid(2.0 * PI);
                let end = a1.rem_euclid(2.0 * PI);
                let within = if start <= end {
                    angle >= start && angle <= end
                } else {
                    angle >= start || angle <= end
                };
                if within {
                    (distance - r).abs() - w * 0.5
                } else {
                    let p0 = (cx + r * a0.cos(), cy + r * a0.sin());
                    let p1 = (cx + r * a1.cos(), cy + r * a1.sin());
                    segment_distance(x, y, p0.0, p0.1, p1.0, p1.1) - w * 0.5
                }
            }
        }
    }
}

fn segment_distance(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let length_squared = abx * abx + aby * aby;
    let t = if length_squared <= f32::EPSILON {
        0.0
    } else {
        (((px - ax) * abx + (py - ay) * aby) / length_squared).clamp(0.0, 1.0)
    };
    let cx = ax + abx * t;
    let cy = ay + aby * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

struct Canvas {
    size: u32,
    premultiplied: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(size: u32) -> Self {
        Self {
            size,
            premultiplied: vec![[0.0; 4]; (size * size) as usize],
        }
    }

    fn fill(&mut self, shape: Shape, color: [f32; 4]) {
        let size = self.size;
        let samples = 3;
        for py in 0..size {
            for px in 0..size {
                let mut covered = 0u32;
                for sy in 0..samples {
                    for sx in 0..samples {
                        let fx = px as f32 + (sx as f32 + 0.5) / samples as f32;
                        let fy = py as f32 + (sy as f32 + 0.5) / samples as f32;
                        if shape.sdf(fx, fy) <= 0.0 {
                            covered += 1;
                        }
                    }
                }
                if covered == 0 {
                    continue;
                }
                let coverage = covered as f32 / (samples * samples) as f32;
                let source_alpha = color[3] * coverage;
                let destination = &mut self.premultiplied[(py * size + px) as usize];
                for channel in 0..3 {
                    destination[channel] =
                        color[channel] * source_alpha + destination[channel] * (1.0 - source_alpha);
                }
                destination[3] = source_alpha + destination[3] * (1.0 - source_alpha);
            }
        }
    }

    fn into_image(self) -> IconImage {
        let mut rgba = Vec::with_capacity(self.premultiplied.len() * 4);
        for pixel in self.premultiplied {
            let alpha = pixel[3];
            rgba.push(255);
            rgba.push(255);
            rgba.push(255);
            rgba.push(0);
            let base = rgba.len() - 4;
            if alpha <= 0.0001 {
                continue;
            }
            for channel in 0..3 {
                let value = (pixel[channel] / alpha).clamp(0.0, 1.0);
                rgba[base + channel] = (value * 255.0).round() as u8;
            }
            rgba[base + 3] = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        IconImage {
            width: self.size,
            height: self.size,
            rgba,
        }
    }
}

fn rgba(color: egui::Color32) -> [f32; 4] {
    [
        color.r() as f32 / 255.0,
        color.g() as f32 / 255.0,
        color.b() as f32 / 255.0,
        color.a() as f32 / 255.0,
    ]
}

fn glyph_shapes(state: MicState, cx: f32, cy: f32, diameter: f32, time: f32) -> Vec<Shape> {
    let d = diameter;
    let unit = d * 0.01;
    let microphone = |cx: f32, cy: f32| -> Vec<Shape> {
        vec![
            Shape::Capsule {
                ax: cx,
                ay: cy - 25.0 * unit,
                bx: cx,
                by: cy + 2.0 * unit,
                w: 15.5 * unit,
            },
            Shape::Arc {
                cx,
                cy: cy - 5.5 * unit,
                r: 16.5 * unit,
                w: 5.0 * unit,
                a0: 0.05 * PI,
                a1: 0.95 * PI,
            },
            Shape::Capsule {
                ax: cx,
                ay: cy + 10.0 * unit,
                bx: cx,
                by: cy + 21.5 * unit,
                w: 5.0 * unit,
            },
            Shape::Capsule {
                ax: cx - 8.5 * unit,
                ay: cy + 21.5 * unit,
                bx: cx + 8.5 * unit,
                by: cy + 21.5 * unit,
                w: 5.0 * unit,
            },
        ]
    };
    match state {
        MicState::Idle => {
            let mut shapes = microphone(cx, cy);
            shapes.push(Shape::Capsule {
                ax: cx - 24.0 * unit,
                ay: cy + 24.0 * unit,
                bx: cx + 24.0 * unit,
                by: cy - 24.0 * unit,
                w: 6.0 * unit,
            });
            shapes
        }
        MicState::Listening => {
            let mut shapes = microphone(cx, cy);
            for radius in [27.0_f32, 35.0_f32] {
                for (start, end) in [(-0.28 * PI, 0.28 * PI), (0.72 * PI, 1.28 * PI)] {
                    shapes.push(Shape::Arc {
                        cx,
                        cy: cy - 2.0 * unit,
                        r: radius * unit,
                        w: 4.6 * unit,
                        a0: start,
                        a1: end,
                    });
                }
            }
            shapes
        }
        MicState::Processing => {
            let start = -PI * 0.5 + time * 2.0 * PI;
            vec![Shape::Arc {
                cx,
                cy,
                r: 18.5 * unit,
                w: 6.0 * unit,
                a0: start,
                a1: start + 4.6,
            }]
        }
        MicState::Paused => vec![
            Shape::RoundRect {
                x0: cx - 16.0 * unit,
                y0: cy - 18.0 * unit,
                x1: cx - 5.0 * unit,
                y1: cy + 18.0 * unit,
                r: 3.0 * unit,
            },
            Shape::RoundRect {
                x0: cx + 5.0 * unit,
                y0: cy - 18.0 * unit,
                x1: cx + 16.0 * unit,
                y1: cy + 18.0 * unit,
                r: 3.0 * unit,
            },
        ],
        MicState::Error => vec![
            Shape::Capsule {
                ax: cx,
                ay: cy - 20.0 * unit,
                bx: cx,
                by: cy + 3.5 * unit,
                w: 8.5 * unit,
            },
            Shape::Circle {
                cx,
                cy: cy + 18.0 * unit,
                r: 5.0 * unit,
            },
        ],
    }
}

fn lyre_shapes(
    cx: f32,
    cy: f32,
    diameter: f32,
    frame: [f32; 4],
    accent: [f32; 4],
) -> Vec<(Shape, [f32; 4])> {
    let scale = diameter / 128.0;
    let x = |v: f32| cx + (v - 64.0) * scale;
    let y = |v: f32| cy + (v - 64.0) * scale;
    let line = |ax: f32, ay: f32, bx: f32, by: f32, w: f32| Shape::Capsule {
        ax: x(ax),
        ay: y(ay),
        bx: x(bx),
        by: y(by),
        w: w * scale,
    };
    vec![
        (
            Shape::Arc {
                cx: x(64.0),
                cy: y(60.0),
                r: 24.0 * scale,
                w: 8.5 * scale,
                a0: 0.0,
                a1: PI,
            },
            frame,
        ),
        (line(40.0, 60.0, 34.0, 30.0, 8.5), frame),
        (line(88.0, 60.0, 94.0, 30.0, 8.5), frame),
        (line(34.0, 30.0, 94.0, 30.0, 8.5), frame),
        (line(34.0, 30.0, 28.0, 25.0, 8.5), frame),
        (line(94.0, 30.0, 100.0, 25.0, 8.5), frame),
        (line(54.5, 39.0, 54.5, 72.0, 6.0), accent),
        (line(64.0, 39.0, 64.0, 83.0, 6.0), accent),
        (line(73.5, 39.0, 73.5, 70.0, 6.0), accent),
        (line(83.5, 18.0, 83.5, 108.0, 8.0), accent),
        (line(76.5, 18.0, 90.5, 18.0, 8.0), accent),
        (line(76.5, 108.0, 90.5, 108.0, 8.0), accent),
    ]
}

pub fn state_icon(state: MicState, size: u32) -> IconImage {
    let palette: &Palette = &LIGHT;
    let s = size as f32;
    let mut canvas = Canvas::new(size);
    let center = s * 0.5;
    let radius = s * 0.47;
    canvas.fill(
        Shape::Circle {
            cx: center,
            cy: center,
            r: radius,
        },
        rgba(state.color(palette)),
    );
    let glyph_scale = s * 0.58;
    for shape in glyph_shapes(state, center, center, glyph_scale, 0.0) {
        canvas.fill(shape, rgba(palette.glyph_on(state)));
    }
    canvas.into_image()
}

pub fn app_icon(size: u32) -> IconImage {
    let palette = &LIGHT;
    let s = size as f32;
    let mut canvas = Canvas::new(size);
    canvas.fill(
        Shape::RoundRect {
            x0: s * 0.03125,
            y0: s * 0.03125,
            x1: s * 0.96875,
            y1: s * 0.96875,
            r: s * 0.211,
        },
        rgba(palette.primary),
    );
    let frame = [0.98, 0.97, 0.96, 1.0];
    let accent = rgba(palette.accent);
    for (shape, color) in lyre_shapes(s * 0.5, s * 0.5, s * 0.72, frame, accent) {
        canvas.fill(shape, color);
    }
    canvas.into_image()
}

pub fn preview_tray_icons() -> Vec<IconImage> {
    MicState::ALL
        .iter()
        .map(|state| state_icon(*state, 32))
        .collect()
}
