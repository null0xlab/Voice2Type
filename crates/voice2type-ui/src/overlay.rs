use std::f32::consts::PI;

use egui::epaint::PathStroke;
use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Shape,
    Stroke, Vec2,
};

use voice2type_core::i18n::{t, tf, ui_is_rtl};

use crate::bidi::{has_rtl, paint_bidi_text, text_base_is_rtl, wrapped_bidi_galleys};
use crate::theme::{MicState, Palette, with_alpha};

pub const MENU_WIDTH: f32 = 252.0;
pub const MENU_ROW_HEIGHT: f32 = 34.0;
pub const MENU_PADDING_V: f32 = 6.0;
pub const MENU_SEPARATOR_HEIGHT: f32 = 9.0;
pub const MENU_ROW_COUNT: usize = 5;
pub const BUBBLE_MAX_WIDTH: f32 = 360.0;
pub const BUBBLE_PADDING_X: f32 = 12.0;
pub const BUBBLE_PADDING_Y: f32 = 7.0;
pub const BUBBLE_GAP: f32 = 10.0;
pub const RING_PADDING: f32 = 14.0;
pub const MENU_GAP: f32 = 12.0;
pub const MENU_EDGE_MARGIN: f32 = 4.0;
pub const PULSE_PERIOD_SECONDS: f32 = 1.6;
pub const SPINNER_PERIOD_SECONDS: f32 = 1.0;

#[derive(Clone, Debug, PartialEq)]
pub struct LanguageOption {
    pub code: String,
    pub label: String,
    pub active: bool,
    pub provider: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayModel {
    pub visible: bool,
    pub state: MicState,
    pub mic_logical_px: f32,
    pub opacity: f32,
    pub dark: bool,
    pub reduced_motion: bool,
    pub time_seconds: f32,
    pub live_text: bool,
    pub bubble_text: String,
    pub bubble_is_error: bool,
    pub menu_open: bool,
    pub language_submenu_open: bool,
    pub languages: Vec<LanguageOption>,
    pub continuous_on: bool,
    pub continuous_paused: bool,
    pub hover_menu: Option<usize>,
    pub hover_submenu: Option<usize>,
}

impl Default for OverlayModel {
    fn default() -> Self {
        Self {
            visible: true,
            state: MicState::Idle,
            mic_logical_px: 40.0,
            opacity: 1.0,
            dark: false,
            reduced_motion: false,
            time_seconds: 0.0,
            live_text: true,
            bubble_text: String::new(),
            bubble_is_error: false,
            menu_open: false,
            language_submenu_open: false,
            languages: Vec::new(),
            continuous_on: false,
            continuous_paused: false,
            hover_menu: None,
            hover_submenu: None,
        }
    }
}

impl OverlayModel {
    pub fn pause_row_label(&self) -> &'static str {
        if self.continuous_on && self.continuous_paused {
            t("Resume Listening")
        } else {
            t("Pause Listening")
        }
    }

    pub fn pause_row_enabled(&self) -> bool {
        self.continuous_on
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverlayAction {
    PauseResume,
    HideMic,
    OpenSettings,
    Quit,
    ToggleLanguageSubmenu,
    SelectLanguage(String),
    CloseMenus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayHit {
    Mic,
    MenuRow(usize),
    SubmenuRow(usize),
}

#[derive(Clone, Debug)]
pub struct BubbleLayout {
    pub rect: Rect,
    pub text: String,
    pub is_error: bool,
    pub line_height: f32,
}

#[derive(Clone, Debug)]
pub struct MenuRowLayout {
    pub index: usize,
    pub rect: Rect,
    pub label: String,
    pub enabled: bool,
    pub hovered: bool,
    pub has_submenu: bool,
}

#[derive(Clone, Debug)]
pub struct SubmenuRowLayout {
    pub rect: Rect,
    pub label: String,
    pub note: String,
    pub active: bool,
    pub enabled: bool,
    pub hovered: bool,
    pub code: Option<String>,
}

#[derive(Clone, Debug)]
pub struct LanguageBadgeLayout {
    pub rect: Rect,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct OverlayLayout {
    pub window_x: i32,
    pub window_y: i32,
    pub window_w: i32,
    pub window_h: i32,
    pub ppp: f32,
    pub local_origin: Pos2,
    pub mic_center: Pos2,
    pub mic_radius: f32,
    pub language_badge: Option<LanguageBadgeLayout>,
    pub bubble: Option<BubbleLayout>,
    pub menu: Option<Rect>,
    pub menu_rows: Vec<MenuRowLayout>,
    pub submenu: Option<Rect>,
    pub submenu_rows: Vec<SubmenuRowLayout>,
}

impl OverlayLayout {
    pub fn screen_size(&self) -> Vec2 {
        Vec2::new(
            self.window_w as f32 / self.ppp,
            self.window_h as f32 / self.ppp,
        )
    }

    pub fn screen_to_local(&self, screen_px: (i32, i32)) -> Pos2 {
        Pos2::new(
            (screen_px.0 - self.window_x) as f32 / self.ppp,
            (screen_px.1 - self.window_y) as f32 / self.ppp,
        )
    }

    pub fn hit_test(&self, local: Pos2) -> Option<OverlayHit> {
        if self.mic_hit(local) {
            return Some(OverlayHit::Mic);
        }
        for (position, row) in self.submenu_rows.iter().enumerate() {
            if row.rect.contains(local) && row.code.is_some() {
                return Some(OverlayHit::SubmenuRow(position));
            }
        }
        for row in &self.menu_rows {
            if row.rect.contains(local) {
                return Some(OverlayHit::MenuRow(row.index));
            }
        }
        if let Some(rect) = self.menu
            && rect.contains(local)
        {
            return Some(OverlayHit::MenuRow(usize::MAX));
        }
        if let Some(rect) = self.submenu
            && rect.contains(local)
        {
            return Some(OverlayHit::SubmenuRow(usize::MAX));
        }
        None
    }

    pub fn mic_hit(&self, local: Pos2) -> bool {
        local.distance(self.mic_center) <= self.mic_radius + 2.0
            || self
                .language_badge
                .as_ref()
                .is_some_and(|badge| badge.rect.contains(local))
    }

    pub fn menu_row_at(&self, local: Pos2) -> Option<usize> {
        self.menu_rows
            .iter()
            .find(|row| row.rect.contains(local))
            .map(|row| row.index)
    }

    pub fn submenu_row_at(&self, local: Pos2) -> Option<usize> {
        self.submenu_rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.rect.contains(local) && row.code.is_some())
            .map(|(position, _)| position)
    }

    pub fn action_at(&self, local: Pos2) -> Option<OverlayAction> {
        if !self.submenu_rows.is_empty() {
            for row in &self.submenu_rows {
                if row.rect.contains(local) {
                    return row.code.clone().map(OverlayAction::SelectLanguage);
                }
            }
        }
        for row in &self.menu_rows {
            if row.rect.contains(local) {
                return match row.index {
                    0 => Some(OverlayAction::ToggleLanguageSubmenu),
                    1 if row.enabled => Some(OverlayAction::PauseResume),
                    2 => Some(OverlayAction::HideMic),
                    3 => Some(OverlayAction::OpenSettings),
                    4 => Some(OverlayAction::Quit),
                    _ => None,
                };
            }
        }
        if let Some(rect) = self.menu
            && rect.contains(local)
        {
            return Some(OverlayAction::CloseMenus);
        }
        if let Some(rect) = self.submenu
            && rect.contains(local)
        {
            return Some(OverlayAction::CloseMenus);
        }
        None
    }

    pub fn hit_passthrough(&self, local: Pos2) -> bool {
        self.hit_test(local).is_none()
    }
}

pub fn compute_layout(
    ctx: &Context,
    model: &OverlayModel,
    mic_center_px: (f32, f32),
    ppp: f32,
    work_px: voice2type_core::position::WorkArea,
) -> OverlayLayout {
    let ppp = if ppp.is_finite() && ppp > 0.25 {
        ppp
    } else {
        1.0
    };
    let c = Pos2::new(mic_center_px.0 / ppp, mic_center_px.1 / ppp);
    let work = Rect::from_min_size(
        Pos2::new(work_px.x / ppp, work_px.y / ppp),
        Vec2::new(work_px.width / ppp, work_px.height / ppp),
    );
    let radius = (model.mic_logical_px * 0.5).max(8.0);
    let pad = RING_PADDING;
    let mut bounds = Rect::from_min_max(
        Pos2::new(c.x - radius - pad, c.y - radius - pad),
        Pos2::new(c.x + radius + pad, c.y + radius + pad),
    );

    let mut language_badge = None;
    if model.visible
        && let Some(active) = model.languages.iter().find(|language| language.active)
    {
        let text = active.code.to_uppercase();
        let font = FontId::proportional(9.5);
        let width = ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(text.clone(), font, Color32::WHITE)
                .size()
                .x
        });
        let w = (width + 12.0).max(24.0);
        let h = 15.0;
        let rect = Rect::from_center_size(
            Pos2::new(c.x, c.y + radius + 1.0 + h * 0.5),
            Vec2::new(w, h),
        );
        bounds = bounds.union(rect);
        language_badge = Some(LanguageBadgeLayout { rect, text });
    }

    let mut bubble = None;
    if model.visible && model.live_text && !model.bubble_text.trim().is_empty() {
        let font = FontId::proportional(13.5);
        let text = model.bubble_text.clone();
        let text_max_width = BUBBLE_MAX_WIDTH - 2.0 * BUBBLE_PADDING_X;
        let line_height = ctx.fonts_mut(|fonts| fonts.row_height(&font));
        let (text_width, text_height) = if has_rtl(&text) {
            let galleys =
                wrapped_bidi_galleys(ctx, &text, font.clone(), Color32::WHITE, text_max_width, 2);
            let width = galleys
                .iter()
                .map(|galley| galley.size().x)
                .fold(0.0_f32, f32::max)
                .min(text_max_width);
            let height: f32 = galleys
                .iter()
                .map(|galley| galley.size().y)
                .sum::<f32>()
                .min(2.0 * line_height);
            (width, height)
        } else {
            let galley = ctx.fonts_mut(|fonts| {
                fonts.layout(text, font.clone(), Color32::WHITE, text_max_width)
            });
            (
                galley.size().x.min(text_max_width),
                galley.size().y.min(2.0 * line_height),
            )
        };
        let w = (text_width + 2.0 * BUBBLE_PADDING_X).clamp(72.0, BUBBLE_MAX_WIDTH);
        let h = text_height + 2.0 * BUBBLE_PADDING_Y;
        let mut left = c.x - w * 0.5;
        let min_left = work.left() + 6.0;
        let max_left = (work.right() - 6.0 - w).max(min_left);
        left = left.clamp(min_left, max_left);
        let mut top = c.y - radius - BUBBLE_GAP - h;
        if top < work.top() + 4.0 {
            top = c.y + radius + BUBBLE_GAP;
        }
        let rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(w, h));
        bounds = bounds.union(rect);
        bubble = Some(BubbleLayout {
            rect,
            text: model.bubble_text.clone(),
            is_error: model.bubble_is_error,
            line_height,
        });
    }

    let mut menu = None;
    let mut menu_rows = Vec::new();
    let mut submenu = None;
    let mut submenu_rows = Vec::new();
    if model.visible && model.menu_open {
        let menu_h =
            MENU_ROW_COUNT as f32 * MENU_ROW_HEIGHT + MENU_SEPARATOR_HEIGHT + 2.0 * MENU_PADDING_V;
        let rtl = ui_is_rtl();
        let preferred = if rtl {
            c.x - radius - MENU_GAP - MENU_WIDTH
        } else {
            c.x + radius + MENU_GAP
        };
        let fallback = if rtl {
            c.x + radius + MENU_GAP
        } else {
            c.x - radius - MENU_GAP - MENU_WIDTH
        };
        let mut left = preferred;
        if left < work.left() + MENU_EDGE_MARGIN
            || left + MENU_WIDTH > work.right() - MENU_EDGE_MARGIN
        {
            left = fallback;
        }
        let left = left.clamp(
            work.left() + MENU_EDGE_MARGIN,
            (work.right() - MENU_EDGE_MARGIN - MENU_WIDTH).max(work.left() + MENU_EDGE_MARGIN),
        );
        let top = (c.y - radius - 12.0).clamp(
            work.top() + MENU_EDGE_MARGIN,
            (work.bottom() - MENU_EDGE_MARGIN - menu_h).max(work.top() + MENU_EDGE_MARGIN),
        );
        let menu_rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(MENU_WIDTH, menu_h));
        let labels = [
            t("Switch Language").to_string(),
            model.pause_row_label().to_string(),
            t("Hide Mic").to_string(),
            t("Open Settings").to_string(),
            t("Quit").to_string(),
        ];
        let enabled = [true, model.pause_row_enabled(), true, true, true];
        let mut y = top + MENU_PADDING_V;
        for index in 0..MENU_ROW_COUNT {
            if index == 3 {
                y += MENU_SEPARATOR_HEIGHT;
            }
            let rect = Rect::from_min_size(
                Pos2::new(left + 4.0, y),
                Vec2::new(MENU_WIDTH - 8.0, MENU_ROW_HEIGHT),
            );
            menu_rows.push(MenuRowLayout {
                index,
                rect,
                label: labels[index].clone(),
                enabled: enabled[index],
                hovered: model.hover_menu == Some(index) && enabled[index],
                has_submenu: index == 0,
            });
            y += MENU_ROW_HEIGHT;
        }
        bounds = bounds.union(menu_rect);
        menu = Some(menu_rect);

        if model.language_submenu_open {
            let max_rows = (((work.height() - 2.0 * MENU_EDGE_MARGIN - 2.0 * MENU_PADDING_V)
                / MENU_ROW_HEIGHT)
                .floor() as usize)
                .max(1);
            let mut entries: Vec<SubmenuRowLayout> = Vec::new();
            let note_row = |label: &str| SubmenuRowLayout {
                rect: Rect::NOTHING,
                label: label.to_string(),
                note: String::new(),
                active: false,
                enabled: false,
                hovered: false,
                code: None,
            };
            if model.languages.is_empty() {
                entries.push(note_row(t("No languages installed")));
            } else if model.languages.len() == 1 {
                entries.push(note_row(t("(no other languages installed)")));
            }
            let available_for_languages =
                max_rows.saturating_sub(if entries.is_empty() { 0 } else { 1 });
            let mut languages = model.languages.clone();
            let extra_note =
                if languages.len() > available_for_languages && available_for_languages >= 1 {
                    let shown = available_for_languages.saturating_sub(1);
                    let hidden = languages.len() - shown;
                    languages.truncate(shown);
                    Some(tf(
                        "+{hidden} more in Settings",
                        &[("hidden", &hidden.to_string())],
                    ))
                } else {
                    None
                };
            for (position, language) in languages.iter().enumerate() {
                entries.push(SubmenuRowLayout {
                    rect: Rect::NOTHING,
                    label: language.label.clone(),
                    note: language.provider.clone(),
                    active: language.active,
                    enabled: true,
                    hovered: model.hover_submenu == Some(position),
                    code: Some(language.code.clone()),
                });
            }
            if let Some(note) = extra_note {
                entries.push(note_row(&note));
            }
            let sub_h = entries.len() as f32 * MENU_ROW_HEIGHT + 2.0 * MENU_PADDING_V;
            let mut sub_left = if rtl {
                menu_rect.left() - 4.0 - MENU_WIDTH
            } else {
                menu_rect.right() + 4.0
            };
            if sub_left < work.left() + MENU_EDGE_MARGIN
                || sub_left + MENU_WIDTH > work.right() - MENU_EDGE_MARGIN
            {
                sub_left = if rtl {
                    menu_rect.right() + 4.0
                } else {
                    menu_rect.left() - 4.0 - MENU_WIDTH
                };
            }
            let sub_left = sub_left.clamp(
                work.left() + MENU_EDGE_MARGIN,
                (work.right() - MENU_EDGE_MARGIN - MENU_WIDTH).max(work.left() + MENU_EDGE_MARGIN),
            );
            let sub_top = (menu_rows[0].rect.top() - MENU_PADDING_V).clamp(
                work.top() + MENU_EDGE_MARGIN,
                (work.bottom() - MENU_EDGE_MARGIN - sub_h).max(work.top() + MENU_EDGE_MARGIN),
            );
            let sub_rect =
                Rect::from_min_size(Pos2::new(sub_left, sub_top), Vec2::new(MENU_WIDTH, sub_h));
            let mut y = sub_top + MENU_PADDING_V;
            for entry in &mut entries {
                entry.rect = Rect::from_min_size(
                    Pos2::new(sub_left + 4.0, y),
                    Vec2::new(MENU_WIDTH - 8.0, MENU_ROW_HEIGHT),
                );
                y += MENU_ROW_HEIGHT;
            }
            submenu_rows = entries;
            bounds = bounds.union(sub_rect);
            submenu = Some(sub_rect);
        }
    }

    let left_px = (bounds.left() * ppp).floor() as i32;
    let top_px = (bounds.top() * ppp).floor() as i32;
    let right_px = (bounds.right() * ppp).ceil() as i32;
    let bottom_px = (bounds.bottom() * ppp).ceil() as i32;
    let window_w = (right_px - left_px).max(1);
    let window_h = (bottom_px - top_px).max(1);
    let origin_logical = Pos2::new(left_px as f32 / ppp, top_px as f32 / ppp);
    let shift = Vec2::new(-origin_logical.x, -origin_logical.y);
    let shift_rect = |rect: Rect| rect.translate(shift);

    let local_origin = origin_logical;
    let mic_center = Pos2::new(c.x, c.y) + shift;
    let language_badge = language_badge.map(|mut badge| {
        badge.rect = shift_rect(badge.rect);
        badge
    });
    let bubble = bubble.map(|mut bubble| {
        bubble.rect = shift_rect(bubble.rect);
        bubble
    });
    let menu = menu.map(shift_rect);
    for row in &mut menu_rows {
        row.rect = shift_rect(row.rect);
    }
    let submenu = submenu.map(shift_rect);
    for row in &mut submenu_rows {
        row.rect = shift_rect(row.rect);
    }

    OverlayLayout {
        window_x: left_px,
        window_y: top_px,
        window_w,
        window_h,
        ppp,
        local_origin,
        mic_center,
        mic_radius: radius,
        language_badge,
        bubble,
        menu,
        menu_rows,
        submenu,
        submenu_rows,
    }
}

pub fn paint_overlay(ctx: &Context, model: &OverlayModel, layout: &OverlayLayout) {
    let palette = Palette::for_mode(model.dark);
    let clip = Rect::from_min_size(Pos2::ZERO, layout.screen_size());
    let painter = Painter::new(
        ctx.clone(),
        LayerId::new(Order::Foreground, Id::unique("voice2type-overlay")),
        clip,
    );
    if !model.visible {
        return;
    }
    let opacity = voice2type_core::position::clamp_opacity(model.opacity);
    paint_circle(&painter, model, layout, &palette, opacity);
    if let Some(badge) = &layout.language_badge {
        paint_language_badge(&painter, badge, &palette, opacity);
    }
    if let Some(bubble) = &layout.bubble {
        paint_bubble(&painter, bubble, &palette, opacity);
    }
    paint_menu(&painter, model, layout, &palette);
}

fn paint_circle(
    painter: &Painter,
    model: &OverlayModel,
    layout: &OverlayLayout,
    palette: &Palette,
    opacity: f32,
) {
    let center = layout.mic_center;
    let r = layout.mic_radius;
    let d = r * 2.0;
    let color = model.state.color(palette);
    if model.state == MicState::Listening {
        let phase = (model.time_seconds / PULSE_PERIOD_SECONDS).fract();
        let pulse_color = with_alpha(color, 0.45 * (1.0 - phase) * opacity);
        if !model.reduced_motion {
            painter.circle_stroke(center, r + 2.0 + phase * 8.0, Stroke::new(2.0, pulse_color));
        } else {
            painter.circle_stroke(
                center,
                r + 3.5,
                Stroke::new(2.0, with_alpha(color, 0.4 * opacity)),
            );
        }
    }
    painter.circle_filled(
        center + Vec2::new(0.0, 1.5),
        r + 2.0,
        with_alpha(palette.shadow, 0.16 * opacity),
    );
    painter.circle_filled(
        center + Vec2::new(0.0, 0.5),
        r + 0.8,
        with_alpha(palette.shadow, 0.20 * opacity),
    );
    let outlined = model.state == MicState::Idle;
    if outlined {
        painter.circle_filled(center, r, with_alpha(palette.surface, opacity));
        painter.circle_stroke(
            center,
            (r - 1.2).max(1.0),
            Stroke::new(2.2, with_alpha(color, opacity)),
        );
    } else {
        painter.circle_filled(center, r, with_alpha(color, opacity));
        painter.circle_stroke(
            center,
            (r - 0.5).max(1.0),
            Stroke::new(1.0, with_alpha(Color32::WHITE, 0.10 * opacity)),
        );
    }
    let glyph = if outlined {
        with_alpha(color, opacity)
    } else {
        with_alpha(palette.glyph_on(model.state), opacity)
    };
    paint_glyph(painter, model.state, center, d, glyph, model.time_seconds);
}

pub fn paint_glyph(
    painter: &Painter,
    state: MicState,
    center: Pos2,
    d: f32,
    color: Color32,
    time: f32,
) {
    let u = d * 0.01;
    let cx = center.x;
    let cy = center.y;
    match state {
        MicState::Idle => {
            let body_w = 15.5 * u;
            let body = Rect::from_min_max(
                Pos2::new(cx - body_w * 0.5, cy - 25.0 * u),
                Pos2::new(cx + body_w * 0.5, cy + 2.0 * u + body_w * 0.5),
            );
            painter.rect_filled(body, CornerRadius::same((body_w * 0.5) as u8), color);
            let arc_r = 16.5 * u;
            let arc_c = Pos2::new(cx, cy - 5.5 * u);
            let mut points = Vec::new();
            let steps = 18;
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let angle = (0.05 + 0.90 * t) * PI;
                points.push(Pos2::new(
                    arc_c.x + arc_r * angle.cos(),
                    arc_c.y + arc_r * angle.sin(),
                ));
            }
            let stroke_width = (5.0 * u).max(1.4);
            painter.add(Shape::line(points, PathStroke::new(stroke_width, color)));
            let stem_top = Pos2::new(cx, cy + 10.0 * u);
            let stem_bottom = Pos2::new(cx, cy + 21.5 * u);
            painter.line_segment([stem_top, stem_bottom], Stroke::new(stroke_width, color));
            painter.line_segment(
                [
                    Pos2::new(cx - 8.5 * u, cy + 21.5 * u),
                    Pos2::new(cx + 8.5 * u, cy + 21.5 * u),
                ],
                Stroke::new(stroke_width, color),
            );
        }
        MicState::Listening => {
            let heights = [4.0_f32, 7.2, 10.4, 6.4, 4.4];
            let bar_w = (3.6 * u).max(1.5);
            let radius = CornerRadius::same((bar_w * 0.5) as u8);
            for (index, base) in heights.iter().enumerate() {
                let offset = (index as f32 - 2.0) * (7.6 * u);
                let wobble = 1.0 - 0.22 * ((time * 5.2) + index as f32 * 0.85).sin();
                let height = (base * u * 2.0 * wobble).max(bar_w * 1.4);
                let bar =
                    Rect::from_center_size(Pos2::new(cx + offset, cy), Vec2::new(bar_w, height));
                painter.rect_filled(bar, radius, color);
            }
        }
        MicState::Processing => {
            let ring_r = 18.5 * u;
            let stroke_width = (6.0 * u).max(1.6);
            let background = with_alpha(color, 0.22);
            painter.circle_stroke(center, ring_r, Stroke::new(stroke_width, background));
            let start = -PI * 0.5 + (time / SPINNER_PERIOD_SECONDS).fract() * 2.0 * PI;
            let mut points = Vec::new();
            let steps = 26;
            for step in 0..=steps {
                let t = step as f32 / steps as f32;
                let angle = start + 4.6 * t;
                points.push(Pos2::new(
                    cx + ring_r * angle.cos(),
                    cy + ring_r * angle.sin(),
                ));
            }
            painter.add(Shape::line(points, PathStroke::new(stroke_width, color)));
        }
        MicState::Paused => {
            let bar_w = 11.0 * u;
            let left = Rect::from_min_max(
                Pos2::new(cx - 16.0 * u, cy - 18.0 * u),
                Pos2::new(cx - 16.0 * u + bar_w, cy + 18.0 * u),
            );
            let right = Rect::from_min_max(
                Pos2::new(cx + 5.0 * u, cy - 18.0 * u),
                Pos2::new(cx + 5.0 * u + bar_w, cy + 18.0 * u),
            );
            let corner = CornerRadius::same((3.0 * u).max(1.0) as u8);
            painter.rect_filled(left, corner, color);
            painter.rect_filled(right, corner, color);
        }
        MicState::Error => {
            let top = Pos2::new(cx, cy - 21.0 * u);
            let left = Pos2::new(cx - 21.0 * u, cy + 17.0 * u);
            let right = Pos2::new(cx + 21.0 * u, cy + 17.0 * u);
            let stroke = (5.0 * u).max(1.8);
            let mut outline = Vec::with_capacity(4);
            outline.extend([left, top, right, left]);
            painter.add(Shape::line(outline, PathStroke::new(stroke, color)));
            let bar_w = (4.4 * u).max(1.8);
            let bar = Rect::from_min_max(
                Pos2::new(cx - bar_w * 0.5, cy - 7.5 * u),
                Pos2::new(cx + bar_w * 0.5, cy + 4.5 * u),
            );
            painter.rect_filled(bar, CornerRadius::same((bar_w * 0.5) as u8), color);
            painter.circle_filled(Pos2::new(cx, cy + 10.5 * u), (2.5 * u).max(1.4), color);
        }
    }
}

fn paint_language_badge(
    painter: &Painter,
    badge: &LanguageBadgeLayout,
    palette: &Palette,
    opacity: f32,
) {
    let corner = CornerRadius::same(7);
    painter.rect_filled(
        badge.rect.translate(Vec2::new(0.0, 1.0)),
        corner,
        with_alpha(palette.shadow, 0.18 * opacity),
    );
    painter.rect_filled(
        badge.rect,
        corner,
        with_alpha(palette.surface, 0.96 * opacity),
    );
    painter.rect_stroke(
        badge.rect,
        corner,
        Stroke::new(1.0, with_alpha(palette.border_strong, opacity)),
        egui::StrokeKind::Inside,
    );
    paint_bidi_text(
        painter,
        badge.rect.center(),
        Align2::CENTER_CENTER,
        &badge.text,
        FontId::proportional(9.5),
        with_alpha(palette.primary, opacity),
    );
}

fn paint_bubble(painter: &Painter, bubble: &BubbleLayout, palette: &Palette, opacity: f32) {
    let rect = bubble.rect;
    let corner = CornerRadius::same(12);
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 2.0)),
        corner,
        with_alpha(palette.shadow, 0.22 * opacity),
    );
    painter.rect_filled(rect, corner, with_alpha(palette.bubble_bg, opacity));
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(1.0, with_alpha(palette.bubble_border, opacity)),
        egui::StrokeKind::Inside,
    );
    let inner = Rect::from_min_max(
        Pos2::new(
            rect.left() + BUBBLE_PADDING_X,
            rect.top() + BUBBLE_PADDING_Y,
        ),
        Pos2::new(
            rect.right() - BUBBLE_PADDING_X,
            rect.bottom() - BUBBLE_PADDING_Y,
        ),
    );
    let text_color = if bubble.is_error {
        if palette.dark {
            palette.danger
        } else {
            Color32::from_rgb(248, 113, 113)
        }
    } else {
        palette.bubble_text
    };
    let text_color = with_alpha(text_color, opacity);
    let font = FontId::proportional(13.5);
    let wrap =
        (BUBBLE_MAX_WIDTH - 2.0 * BUBBLE_PADDING_X).min(rect.width() - 2.0 * BUBBLE_PADDING_X);
    let clipped = painter.with_clip_rect(inner);
    if has_rtl(&bubble.text) {
        let galleys = wrapped_bidi_galleys(painter.ctx(), &bubble.text, font, text_color, wrap, 2);
        let rtl = text_base_is_rtl(&bubble.text);
        let mut y = inner.top();
        for galley in galleys {
            let x = if rtl {
                inner.right() - galley.size().x
            } else {
                inner.left()
            };
            clipped.galley(Pos2::new(x, y), galley.clone(), text_color);
            y += galley.size().y;
        }
    } else {
        let mut galley = painter.layout(bubble.text.clone(), font, text_color, wrap);
        let max_height = 2.0 * bubble.line_height;
        if galley.size().y > max_height + 0.5 {
            let mut job = egui::text::LayoutJob::simple(
                bubble.text.clone(),
                FontId::proportional(13.5),
                text_color,
                wrap,
            );
            job.wrap.max_rows = 2;
            job.wrap.break_anywhere = false;
            job.wrap.overflow_character = Some('…');
            galley = painter.layout_job(job);
        }
        clipped.galley(inner.min, galley, text_color);
    }
}

fn paint_menu(painter: &Painter, model: &OverlayModel, layout: &OverlayLayout, palette: &Palette) {
    let shadow = with_alpha(palette.shadow, 0.25);
    let rtl = ui_is_rtl();
    if let Some(rect) = layout.menu {
        let corner = CornerRadius::same(10);
        painter.rect_filled(rect.translate(Vec2::new(0.0, 3.0)), corner, shadow);
        painter.rect_filled(rect, corner, palette.menu_bg);
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        for row in &layout.menu_rows {
            if row.hovered {
                painter.rect_filled(row.rect, CornerRadius::same(6), palette.menu_hover);
            }
            let text_color = if row.enabled {
                palette.text
            } else {
                with_alpha(palette.text, 0.42)
            };
            if rtl {
                paint_bidi_text(
                    painter,
                    Pos2::new(row.rect.right() - 12.0, row.rect.center().y),
                    Align2::RIGHT_CENTER,
                    &row.label,
                    FontId::proportional(13.5),
                    text_color,
                );
            } else {
                paint_bidi_text(
                    painter,
                    Pos2::new(row.rect.left() + 12.0, row.rect.center().y),
                    Align2::LEFT_CENTER,
                    &row.label,
                    FontId::proportional(13.5),
                    text_color,
                );
            }
            if row.has_submenu {
                let arrow_x = if rtl {
                    row.rect.left() + 14.0
                } else {
                    row.rect.right() - 14.0
                };
                let cy = row.rect.center().y;
                painter.text(
                    Pos2::new(arrow_x, cy),
                    Align2::CENTER_CENTER,
                    if rtl { "<" } else { ">" },
                    FontId::proportional(17.0),
                    text_color,
                );
                if let Some(active_language) =
                    model.languages.iter().find(|language| language.active)
                {
                    let label = &active_language.label;
                    if rtl {
                        paint_bidi_text(
                            painter,
                            Pos2::new(arrow_x + 12.0, cy),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(12.5),
                            palette.text_muted,
                        );
                    } else {
                        paint_bidi_text(
                            painter,
                            Pos2::new(arrow_x - 12.0, cy),
                            Align2::RIGHT_CENTER,
                            label,
                            FontId::proportional(12.5),
                            palette.text_muted,
                        );
                    }
                }
            }
        }
        if let Some(first_below) = layout.menu_rows.get(3) {
            let y = first_below.rect.top() - MENU_SEPARATOR_HEIGHT * 0.5;
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 10.0, y),
                    Pos2::new(rect.right() - 10.0, y),
                ],
                Stroke::new(1.0, palette.border),
            );
        }
    }
    if let Some(rect) = layout.submenu {
        let corner = CornerRadius::same(10);
        painter.rect_filled(rect.translate(Vec2::new(0.0, 3.0)), corner, shadow);
        painter.rect_filled(rect, corner, palette.menu_bg);
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
        for row in &layout.submenu_rows {
            if row.hovered && row.enabled {
                painter.rect_filled(row.rect, CornerRadius::same(6), palette.menu_hover);
            }
            let text_color = if row.enabled {
                palette.text
            } else {
                palette.text_muted
            };
            if rtl {
                paint_bidi_text(
                    painter,
                    Pos2::new(row.rect.right() - 12.0, row.rect.center().y),
                    Align2::RIGHT_CENTER,
                    &row.label,
                    FontId::proportional(13.5),
                    text_color,
                );
            } else {
                paint_bidi_text(
                    painter,
                    Pos2::new(row.rect.left() + 12.0, row.rect.center().y),
                    Align2::LEFT_CENTER,
                    &row.label,
                    FontId::proportional(13.5),
                    text_color,
                );
            }
            if row.active {
                let dot_x = if rtl {
                    row.rect.left() + 16.0
                } else {
                    row.rect.right() - 16.0
                };
                painter.circle_filled(Pos2::new(dot_x, row.rect.center().y), 4.0, palette.accent);
            } else if !row.note.is_empty() {
                if rtl {
                    paint_bidi_text(
                        painter,
                        Pos2::new(row.rect.left() + 12.0, row.rect.center().y),
                        Align2::LEFT_CENTER,
                        &row.note,
                        FontId::proportional(11.5),
                        palette.text_faint,
                    );
                } else {
                    paint_bidi_text(
                        painter,
                        Pos2::new(row.rect.right() - 12.0, row.rect.center().y),
                        Align2::RIGHT_CENTER,
                        &row.note,
                        FontId::proportional(11.5),
                        palette.text_faint,
                    );
                }
            }
        }
    }
}
