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

const APP_ICON_64: &[u8] = include_bytes!("../../../assets/logo/png/voice2type-64.rgba");

pub fn app_icon(_size: u32) -> IconImage {
    IconImage {
        width: 64,
        height: 64,
        rgba: APP_ICON_64.to_vec(),
    }
}

pub fn brand_logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let key = egui::Id::unique("voice2type-brand-logo-texture");
    if let Some(handle) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(key)) {
        return handle;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], APP_ICON_64);
    let handle = ctx.load_texture("voice2type-logo", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(key, handle.clone()));
    handle
}

pub fn preview_tray_icons() -> Vec<IconImage> {
    MicState::ALL
        .iter()
        .map(|state| state_icon(*state, 32))
        .collect()
}
