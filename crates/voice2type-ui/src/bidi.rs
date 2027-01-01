use std::sync::Arc;

use egui::FontSelection;
use egui::epaint::text::ByteIndex;
use egui::text::{LayoutJob, LayoutSection, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, FontId, Galley, Painter, Pos2, Rect, Response, Sense, Ui, Vec2,
    WidgetInfo, WidgetText,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Left,
    Right,
    Neutral,
}

pub fn is_rtl_char(c: char) -> bool {
    matches!(
        c as u32,
        0x0590..=0x05FF
            | 0x0600..=0x06FF
            | 0x0700..=0x074F
            | 0x0750..=0x077F
            | 0x0780..=0x07BF
            | 0x07C0..=0x07FF
            | 0x0800..=0x083F
            | 0x0840..=0x085F
            | 0x0860..=0x086F
            | 0x0870..=0x089F
            | 0x08A0..=0x08FF
            | 0xFB1D..=0xFDFF
            | 0xFE70..=0xFEFF
            | 0x1E800..=0x1E8DF
            | 0x1E900..=0x1E95F
    )
}

pub fn has_rtl(text: &str) -> bool {
    text.chars().any(is_rtl_char)
}

fn is_rtl_digit(c: char) -> bool {
    matches!(c as u32, 0x0660..=0x0669 | 0x06F0..=0x06F9)
}

fn kind_of(c: char) -> Kind {
    if c.is_ascii_digit() || is_rtl_digit(c) {
        return Kind::Left;
    }
    if is_rtl_char(c) {
        return Kind::Right;
    }
    if c.is_alphabetic() {
        return Kind::Left;
    }
    Kind::Neutral
}

fn base_direction(text: &str) -> Kind {
    for c in text.chars() {
        match kind_of(c) {
            Kind::Left => return Kind::Left,
            Kind::Right => return Kind::Right,
            Kind::Neutral => {}
        }
    }
    Kind::Left
}

fn resolved_runs(text: &str, base: Kind) -> (Kind, Vec<(usize, usize, Kind)>) {
    if text.is_empty() {
        return (base, Vec::new());
    }
    let mut chars: Vec<(usize, char)> = text.char_indices().collect();
    chars.push((text.len(), '\0'));
    let count = chars.len() - 1;
    let mut kinds: Vec<Kind> = (0..count).map(|index| kind_of(chars[index].1)).collect();
    let mut index = 0usize;
    while index < count {
        if kinds[index] != Kind::Neutral {
            index += 1;
            continue;
        }
        let start = index;
        while index < count && kinds[index] == Kind::Neutral {
            index += 1;
        }
        let previous = if start > 0 {
            Some(kinds[start - 1])
        } else {
            None
        };
        let next = if index < count {
            Some(kinds[index])
        } else {
            None
        };
        let resolved = match (previous, next) {
            (Some(left), Some(right)) if left == right => left,
            _ => base,
        };
        for kind in &mut kinds[start..index] {
            *kind = resolved;
        }
    }
    let mut runs = Vec::new();
    let mut run_start = 0usize;
    for index in 1..=count {
        let at_end = index == count;
        if !at_end && kinds[index] == kinds[run_start] {
            continue;
        }
        runs.push((chars[run_start].0, chars[index].0, kinds[run_start]));
        run_start = index;
    }
    (base, runs)
}

fn visual_runs(text: &str, base: Kind) -> (Kind, Vec<(usize, usize, Kind)>) {
    let (base, mut runs) = resolved_runs(text, base);
    if base == Kind::Right {
        runs.reverse();
    }
    (base, runs)
}

fn visual_job_line(text: &str, format: &TextFormat, halign: Align, base: Kind) -> LayoutJob {
    let (_, runs) = visual_runs(text, base);
    let mut job = LayoutJob {
        text: String::new(),
        sections: Vec::new(),
        wrap: TextWrapping {
            max_width: f32::INFINITY,
            ..Default::default()
        },
        halign,
        ..Default::default()
    };
    for (start, end, _) in runs {
        let section_start = job.text.len();
        job.text.push_str(&text[start..end]);
        let section_end = job.text.len();
        job.sections.push(LayoutSection {
            leading_space: 0.0,
            byte_range: ByteIndex(section_start)..ByteIndex(section_end),
            format: format.clone(),
            wrap_indent: 0.0,
        });
    }
    job
}

pub fn visual_job(text: &str, format: &TextFormat) -> LayoutJob {
    let mut job = LayoutJob {
        text: String::new(),
        sections: Vec::new(),
        wrap: TextWrapping {
            max_width: f32::INFINITY,
            ..Default::default()
        },
        halign: Align::LEFT,
        ..Default::default()
    };
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            job.text.push('\n');
        }
        let (_, runs) = visual_runs(line, base_direction(line));
        for (start, end, _) in runs {
            let section_start = job.text.len();
            job.text.push_str(&line[start..end]);
            let section_end = job.text.len();
            job.sections.push(LayoutSection {
                leading_space: 0.0,
                byte_range: ByteIndex(section_start)..ByteIndex(section_end),
                format: format.clone(),
                wrap_indent: 0.0,
            });
        }
    }
    job
}

fn wrap_lines(
    text: &str,
    max_width: f32,
    measure: &mut dyn FnMut(&str) -> f32,
) -> Vec<(String, Kind)> {
    let mut lines: Vec<(String, Kind)> = Vec::new();
    for paragraph in text.split('\n') {
        let base = base_direction(paragraph);
        if paragraph.is_empty() {
            lines.push((String::new(), base));
            continue;
        }
        let mut paragraph_lines: Vec<String> = Vec::new();
        let mut current = String::new();
        for token in paragraph.split_inclusive(char::is_whitespace) {
            let trimmed = token.trim_end_matches(char::is_whitespace);
            let trailing = &token[trimmed.len()..];
            if trimmed.is_empty() {
                current.push_str(token);
                continue;
            }
            if current.trim().is_empty() {
                current.clear();
                if max_width.is_infinite() || measure(trimmed) <= max_width {
                    current.push_str(trimmed);
                    current.push_str(trailing);
                    continue;
                }
                let mut chunk = String::new();
                for c in trimmed.chars() {
                    let mut candidate = chunk.clone();
                    candidate.push(c);
                    if !chunk.is_empty() && measure(&candidate) > max_width {
                        paragraph_lines.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(c);
                }
                current = chunk;
                current.push_str(trailing);
                continue;
            }
            let candidate = format!("{current}{token}");
            if max_width.is_infinite() || measure(candidate.trim_end()) <= max_width {
                current = candidate;
            } else {
                paragraph_lines.push(current.trim_end().to_string());
                current.clear();
                if measure(trimmed) <= max_width {
                    current.push_str(trimmed);
                    current.push_str(trailing);
                } else {
                    let mut chunk = String::new();
                    for c in trimmed.chars() {
                        let mut probe = chunk.clone();
                        probe.push(c);
                        if !chunk.is_empty() && measure(&probe) > max_width {
                            paragraph_lines.push(std::mem::take(&mut chunk));
                        }
                        chunk.push(c);
                    }
                    current = chunk;
                    current.push_str(trailing);
                }
            }
        }
        if !current.is_empty() || paragraph_lines.is_empty() {
            paragraph_lines.push(current.trim_end().to_string());
        }
        lines.extend(paragraph_lines.into_iter().map(|line| (line, base)));
    }
    lines
}

pub fn text_base_is_rtl(text: &str) -> bool {
    base_direction(text) == Kind::Right
}

pub fn wrapped_bidi_galleys(
    ctx: &egui::Context,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
    max_rows: usize,
) -> Vec<Arc<Galley>> {
    let format = TextFormat {
        font_id: font,
        color,
        ..Default::default()
    };
    let mut measure = |candidate: &str| -> f32 {
        let job = visual_job_line(candidate, &format, Align::LEFT, base_direction(candidate));
        ctx.fonts_mut(|fonts| fonts.layout_job(job).size().x)
    };
    let mut lines = wrap_lines(text, max_width, &mut measure);
    if lines.len() > max_rows {
        lines.truncate(max_rows);
        if let Some((last, _)) = lines.last_mut() {
            let mut trimmed = last.clone();
            while !trimmed.is_empty() && measure(&format!("{trimmed}…")) > max_width {
                trimmed.pop();
            }
            last.clear();
            last.push_str(&trimmed);
            last.push('…');
        }
    }
    lines
        .iter()
        .map(|(line, base)| {
            let job = visual_job_line(line, &format, Align::LEFT, *base);
            ctx.fonts_mut(|fonts| fonts.layout_job(job))
        })
        .collect()
}

pub fn visual_widget(ui: &Ui, widget: impl Into<WidgetText>) -> WidgetText {
    let widget = widget.into();
    if !has_rtl(widget.text()) {
        return widget;
    }
    let job = widget.into_layout_job(ui.style(), FontSelection::Default, ui.text_valign());
    let format = job
        .sections
        .first()
        .map(|section| section.format.clone())
        .unwrap_or_default();
    WidgetText::LayoutJob(Arc::new(visual_job(&job.text, &format)))
}

pub fn bidi_label(ui: &mut Ui, text: impl Into<WidgetText>) -> Response {
    let widget = text.into();
    let plain = widget.text().to_string();
    if !has_rtl(&plain) {
        return ui.label(widget);
    }
    let job = widget.into_layout_job(ui.style(), FontSelection::Default, ui.text_valign());
    let format = job
        .sections
        .first()
        .map(|section| section.format.clone())
        .unwrap_or_default();
    let max_width = ui.available_width().max(1.0);
    let ctx = ui.ctx().clone();
    let mut measure = |candidate: &str| -> f32 {
        let job = visual_job_line(candidate, &format, Align::LEFT, base_direction(candidate));
        ctx.fonts_mut(|fonts| fonts.layout_job(job).size().x)
    };
    let lines = wrap_lines(&plain, max_width, &mut measure);
    let galleys: Vec<(Arc<Galley>, Kind)> = lines
        .iter()
        .map(|(line, line_base)| {
            let job = visual_job_line(line, &format, Align::LEFT, *line_base);
            (ctx.fonts_mut(|fonts| fonts.layout_job(job)), *line_base)
        })
        .collect();
    let block_width = galleys
        .iter()
        .map(|(galley, _)| galley.size().x)
        .fold(0.0_f32, f32::max)
        .max(0.0);
    let total_height: f32 = galleys.iter().map(|(galley, _)| galley.size().y).sum();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(block_width, total_height), Sense::hover());
    let fallback = ui.visuals().text_color();
    let painter = ui.painter();
    let mut y = rect.top();
    for (galley, line_base) in &galleys {
        let x = if *line_base == Kind::Right {
            rect.right() - galley.size().x
        } else {
            rect.left()
        };
        painter.galley(Pos2::new(x, y), galley.clone(), fallback);
        y += galley.size().y;
    }
    let plain_for_a11y = plain.clone();
    response
        .widget_info(|| WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), &plain_for_a11y));
    response
}

pub fn bidi_galley(painter: &Painter, text: &str, font: FontId, color: Color32) -> Arc<Galley> {
    if !has_rtl(text) {
        return painter.layout_no_wrap(text.to_string(), font, color);
    }
    let format = TextFormat {
        font_id: font,
        color,
        ..Default::default()
    };
    painter.layout_job(visual_job(text, &format))
}

pub fn bidi_elide_galley(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    let layout = |candidate: &str, font: FontId| -> Arc<Galley> {
        if has_rtl(candidate) {
            bidi_galley(painter, candidate, font, color)
        } else {
            painter.layout_no_wrap(candidate.to_string(), font, color)
        }
    };
    let full = layout(text, font.clone());
    if full.size().x <= max_width || text.is_empty() {
        return full;
    }
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()))
        .collect();
    let count = boundaries.len() - 1;
    let mut low = 0usize;
    let mut high = count;
    while low < high {
        let middle = low + (high - low).div_ceil(2);
        let candidate = format!("{}…", &text[..boundaries[middle]]);
        let galley = layout(&candidate, font.clone());
        if galley.size().x <= max_width {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    let candidate = format!("{}…", &text[..boundaries[low]]);
    layout(&candidate, font)
}

pub fn paint_bidi_text(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) -> Rect {
    let galley = bidi_galley(painter, text, font, color);
    let rect = anchor.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job_text(text: &str) -> (String, usize) {
        let job = visual_job(text, &TextFormat::default());
        (job.text, job.sections.len())
    }

    #[test]
    fn rtl_sentence_places_latin_run_in_visual_order() {
        let (text, sections) = job_text("مرحبا Voice2Type بالعالم");
        assert_eq!(sections, 3);
        assert_eq!(text, " بالعالمVoice2Typeمرحبا ");
    }

    #[test]
    fn ltr_sentence_keeps_run_order_and_splits_arabic() {
        let (text, sections) = job_text("Version 2.0 مع العربية");
        assert_eq!(sections, 2);
        assert_eq!(text, "Version 2.0 مع العربية");
    }

    #[test]
    fn digits_stay_as_their_own_left_to_right_run_in_rtl_text() {
        let job = visual_job("الخطوة 3 من 10", &TextFormat::default());
        assert_eq!(job.text, "10 من 3الخطوة ");
        assert_eq!(job.sections.len(), 4);
    }

    #[test]
    fn rtl_paragraph_line_beginning_with_latin_keeps_rtl_run_order() {
        let line = "Voice2Type. تنطبق التغييرات على";
        let (_, runs) = visual_runs(line, Kind::Right);
        let text: String = runs
            .iter()
            .map(|(start, end, _)| &line[*start..*end])
            .collect();
        assert_eq!(text, ". تنطبق التغييرات علىVoice2Type");
        let (_, ltr_runs) = visual_runs(line, Kind::Left);
        let ltr: String = ltr_runs
            .iter()
            .map(|(start, end, _)| &line[*start..*end])
            .collect();
        assert_eq!(ltr, line);
    }

    #[test]
    fn base_direction_detection_handles_mixed_text() {
        assert!(text_base_is_rtl("שלום Voice2Type"));
        assert!(!text_base_is_rtl("Voice2Type שלום"));
        assert!(has_rtl("اردو"));
        assert!(!has_rtl("English"));
    }
}
