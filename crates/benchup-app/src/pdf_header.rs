//! The standard header for every PDF exporter. Content stays below body_top.
use std::fmt::Write;

pub(crate) struct Text {
    pub x: f64,
    /// Right edge for renderers that use a different font than the PDF.
    pub right: Option<f64>,
    pub y: f64,
    pub size: f64,
    pub value: String,
}
pub(crate) struct Header {
    pub graphics: String,
    pub text: Vec<Text>,
    pub body_top: f64,
}
pub(crate) fn layout(
    name: &str,
    subtitle: &str,
    date: &str,
    page: [f64; 2],
    measure: impl Fn(&str, f64) -> f64,
) -> Header {
    layout_inner(name, subtitle, date, page, measure, false)
}

pub(crate) fn paper_layout(
    name: &str,
    subtitle: &str,
    date: &str,
    page: [f64; 2],
    drawing: bool,
) -> Header {
    layout_inner(name, subtitle, date, page, header_width, drawing)
}

fn layout_inner(
    name: &str,
    subtitle: &str,
    date: &str,
    page: [f64; 2],
    measure: impl Fn(&str, f64) -> f64,
    drawing: bool,
) -> Header {
    let [width, height] = page;
    let right = width - 42.;
    let top = height - 57.;
    let mut text = vec![
        Text {
            x: 85.,
            right: None,
            y: top,
            size: 17.,
            value: "BenchUp".into(),
        },
        Text {
            x: 85.,
            right: None,
            y: top - 15.,
            size: 10.,
            value: subtitle.into(),
        },
    ];
    // Combined project and sheet names can use the right half of the paper.
    // Avoid losing drawing height to a second line on wide sheets.
    let max_width = if drawing { width * 0.5 } else { (width * 0.42).min(245.) };
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in name.split_whitespace() {
        let next = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if measure(&next, 20.) <= max_width {
            line = next;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for ch in word.chars() {
            let mut next = line.clone();
            next.push(ch);
            if !line.is_empty() && measure(&next, 20.) > max_width {
                lines.push(std::mem::take(&mut line));
            }
            line.push(ch);
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    let mut y = top;
    for line in lines {
        text.push(Text {
            x: right - measure(&line, 20.),
            right: Some(right),
            y,
            size: 20.,
            value: line,
        });
        y -= 24.;
    }
    text.push(Text {
        x: right - measure(date, 9.),
        right: Some(right),
        y: y + 6.,
        size: 9.,
        value: date.into(),
    });
    let separator = (y - 16.).min(height - 94.);
    Header {
        graphics: format!(
            "q 32 0 0 32 42 {:.3} cm /Logo Do Q\n0.80 0.83 0.80 RG 0.5 w 42 {separator:.3} m {right:.3} {separator:.3} l S\n",
            height - 74.
        ),
        text,
        body_top: separator - 31.,
    }
}
/// The same bundled mark used by Time & Cost Estimates, composited on paper.
pub(crate) fn logo_rgb() -> Vec<u8> {
    let image = image::load_from_memory(include_bytes!("../../../assets/branding/icon-256.png"))
        .expect("valid bundled BenchUp logo")
        .to_rgba8();
    image
        .pixels()
        .flat_map(|p| {
            let a = u32::from(p[3]);
            [0, 1, 2].map(|i| ((u32::from(p[i]) * a + 255 * (255 - a)) / 255) as u8)
        })
        .collect()
}
pub(crate) fn logo_hex_object() -> String {
    let rgb = logo_rgb();
    let mut hex = String::with_capacity(rgb.len() * 2 + 1);
    for byte in rgb {
        let _ = write!(hex, "{byte:02X}");
    }
    hex.push('>');
    format!(
        "<< /Type /XObject /Subtype /Image /Width 256 /Height 256 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} >>\nstream\n{hex}\nendstream",
        hex.len()
    )
}
/// Approximate base-font measurement for existing WinAnsi PDF exporters.
pub(crate) fn base_width(text: &str, size: f64) -> f64 {
    text.chars().count() as f64 * size * 0.54
}
pub(crate) fn literal(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars().filter(|c| !c.is_control()) {
        let b = if (' '..='~').contains(&ch) || ('\u{a0}'..='\u{ff}').contains(&ch) {
            ch as u8
        } else {
            b'?'
        };
        if b == b'(' || b == b')' || b == b'\\' || b >= 128 {
            let _ = write!(out, "\\{b:03o}");
        } else {
            out.push(b as char);
        }
    }
    out
}

/// Helvetica WinAnsi advances in thousandths of an em, for the printable
/// ASCII and Latin-1 ranges emitted by literal(). PDF Tj does not kern pairs.
fn header_width(text: &str, size: f64) -> f64 {
    #[rustfmt::skip]
    const WIDTHS: [u16; 192] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584,
        278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556,
        556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722,
        722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
        667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278,
        278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
        556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500,
        278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, 0,
        278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556,
        584, 333, 737, 333, 400, 584, 333, 333, 333, 556, 537, 278,
        333, 333, 365, 556, 834, 834, 834, 611, 667, 667, 667, 667,
        667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278,
        722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722,
        722, 667, 667, 611, 556, 556, 556, 556, 556, 556, 889, 500,
        556, 556, 556, 556, 278, 278, 278, 278, 556, 556, 556, 556,
        556, 556, 556, 584, 611, 556, 556, 556, 556, 500, 556, 500,
    ];
    if text.chars().any(|ch| ch as u32 > 255) {
        return outline_text(text, size, None);
    }
    let units: u32 = text.chars().filter(|ch| !ch.is_control()).map(|ch| {
        let index = ch as usize - if ch as u32 >= 160 { 64 } else { 32 };
        u32::from(WIDTHS[index])
    }).sum();
    f64::from(units) * size / 1000.
}

/// The title block accommodates full-width CJK glyphs as well as Latin text.
pub(crate) fn paper_width(text: &str, size: f64) -> f64 {
    text.chars().map(|ch| if matches!(ch as u32, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff01..=0xff60) {
        size
    } else {
        size * 0.54
    }).sum()
}

/// Helvetica covers WinAnsi. For other scripts, draw the bundled UI font
/// outlines so a printed project name does not depend on the viewer's fonts.
pub(crate) fn paper_text(commands: &mut String, x: f64, y: f64, size: f64, text: &str) {
    paper_text_in_color(commands, x, y, size, text, "0.15 0.20 0.17");
}

pub(crate) fn paper_text_in_color(commands: &mut String, x: f64, y: f64, size: f64, text: &str, rgb: &str) {
    if text.chars().all(|ch| ch as u32 <= 255) {
        let _ = writeln!(
            commands,
            "{rgb} rg BT /FH {size:.3} Tf 1 0 0 1 {x:.3} {y:.3} Tm ({}) Tj ET",
            literal(text)
        );
        return;
    }
    let _ = writeln!(commands, "q {rgb} rg 1 0 0 1 {x:.3} {y:.3} cm");
    outline_text(text, size, Some(&mut PdfPen { commands, last: [0.; 2] }));
    commands.push_str("Q\n");
}

/// Use exactly the same glyph advances for measuring and emitting outlined text.
fn outline_text(text: &str, size: f64, mut pen: Option<&mut PdfPen<'_>>) -> f64 {
    use skrifa::{
        FontRef, MetadataProvider,
        instance::{LocationRef, Size},
        outline::DrawSettings,
    };
    let latin = FontRef::new(crate::fonts::ROBOTO).unwrap();
    let cjk = crate::fonts::cjk().and_then(|font| FontRef::new(font.bytes()).ok());
    let size = Size::new(size as f32);
    let mut advance = 0.;
    for ch in text.chars().filter(|ch| !ch.is_control()) {
        let font = if latin.charmap().map(ch).is_some() {
            &latin
        } else {
            cjk.as_ref().unwrap_or(&latin)
        };
        let id = font.charmap().map(ch).unwrap_or_default();
        if let Some(pen) = pen.as_deref_mut()
            && let Some(glyph) = font.outline_glyphs().get(id)
        {
            let _ = glyph.draw(
                DrawSettings::unhinted(size, LocationRef::default()),
                pen,
            );
        }
        let width = font
            .glyph_metrics(size, LocationRef::default())
            .advance_width(id)
            .unwrap_or_default();
        advance += f64::from(width);
        if let Some(pen) = pen.as_deref_mut() {
            let _ = writeln!(pen.commands, "f 1 0 0 1 {width:.3} 0 cm");
        }
    }
    advance
}

struct PdfPen<'a> {
    commands: &'a mut String,
    last: [f32; 2],
}

impl skrifa::outline::OutlinePen for PdfPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = writeln!(self.commands, "{x:.3} {y:.3} m");
        self.last = [x, y];
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let _ = writeln!(self.commands, "{x:.3} {y:.3} l");
        self.last = [x, y];
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        // PDF paths accept cubic Beziers.
        let [px, py] = self.last;
        self.curve_to(
            (px + 2. * cx) / 3.,
            (py + 2. * cy) / 3.,
            (x + 2. * cx) / 3.,
            (y + 2. * cy) / 3.,
            x,
            y,
        );
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let _ = writeln!(self.commands, "{a:.3} {b:.3} {c:.3} {d:.3} {x:.3} {y:.3} c");
        self.last = [x, y];
    }
    fn close(&mut self) {
        self.commands.push_str("h\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_heading_and_date_share_the_right_margin() {
        let header = paper_layout("WWW iii · Birdhouse", "Drawings", "2026", [600., 800.], true);
        let title = &header.text[2];
        let date = header.text.last().unwrap();
        assert_eq!(title.right, Some(558.));
        assert_eq!(date.right, title.right);
        assert!((date.x + 4. * 0.556 * 9. - 558.).abs() < 0.001);
        assert!((header_width("Wi", 20.) - 23.32).abs() < 0.001);
        assert!((title.x + header_width(&title.value, title.size) - 558.).abs() < 0.001);
    }
}
