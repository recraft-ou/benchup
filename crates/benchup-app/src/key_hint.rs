//! Splits a translated instruction into text and key names, so that the
//! viewport hint can draw the keys as keycaps.
use benchup_core::tr;
use eframe::egui::{
    self, Color32, FontId, Key, KeyboardShortcut, ModifierNames, Modifiers, Rect, TextFormat,
    cache::{ComputerMut, FrameCache},
};
use std::sync::Arc;

/// How translated instructions write the command modifier of every platform.
const ANY_COMMAND: &str = "Ctrl / ⌘";
const CAP_PADDING: f32 = 5.;
const CAP_HEIGHT: f32 = 16.;
/// Keeps the keycaps of wrapped instructions apart.
const ROW_HEIGHT: f32 = 19.;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text(String),
    Key(String),
}

#[derive(Default)]
struct Splitter;

// Instructions only change with the tool, so later frames reuse the split.
impl ComputerMut<(&str, &str, bool), Arc<[Part]>> for Splitter {
    fn compute(&mut self, (text, names, mac): (&str, &str, bool)) -> Arc<[Part]> {
        split(text, names, mac).into()
    }
}

/// Latin letters next to a key name mean that it is part of a longer word.
/// Chinese text has no spaces, so its characters do not count.
fn joins_word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() && c < '\u{2e80}')
}

/// The key at the start of `rest`: how much text it takes, and its keycap.
fn key_at(rest: &str, names: &str, mac: bool) -> Option<(usize, String)> {
    if let Some(after) = rest.strip_prefix(ANY_COMMAND) {
        let mut chars = after.chars();
        if chars.next() == Some(' ')
            && let Some(letter @ 'A'..='Z') = chars.next()
            && !joins_word(chars.next())
            && let Some(key) = Key::from_name(&letter.to_string())
        {
            let symbols = if mac {
                ModifierNames::SYMBOLS
            } else {
                ModifierNames::NAMES
            };
            let label = KeyboardShortcut::new(Modifiers::COMMAND, key).format(&symbols, mac);
            return Some((ANY_COMMAND.len() + 2, label));
        }
        return Some((ANY_COMMAND.len(), if mac { "⌘" } else { "Ctrl" }.into()));
    }
    names
        .split('|')
        .filter(|name| {
            rest.strip_prefix(name)
                .is_some_and(|after| !name.is_empty() && !joins_word(after.chars().next()))
        })
        .max_by_key(|name| name.len())
        .map(|name| (name.len(), name.to_owned()))
}

fn split(text: &str, names: &str, mac: bool) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut plain = String::new();
    let mut previous = None;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if !joins_word(previous)
            && let Some((len, key)) = key_at(rest, names, mac)
        {
            if !plain.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut plain)));
            }
            parts.push(Part::Key(key));
            previous = rest[..len].chars().next_back();
            rest = &rest[len..];
        } else {
            plain.push(c);
            previous = Some(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !plain.is_empty() {
        parts.push(Part::Text(plain));
    }
    parts
}

fn parts(ctx: &egui::Context, text: &str) -> Arc<[Part]> {
    let mac = ctx.os().is_mac();
    ctx.memory_mut(|memory| {
        memory
            .caches
            .cache::<FrameCache<Arc<[Part]>, Splitter>>()
            .get((text, tr!("tool_hint.key_names"), mac))
            .clone()
    })
}

/// The instruction as one line of text, with the modifier keys of this platform.
pub(crate) fn plain(ctx: &egui::Context, text: &str) -> String {
    parts(ctx, text)
        .iter()
        .map(|part| match part {
            Part::Text(text) | Part::Key(text) => text.as_str(),
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn key_count(text: &str, names: &str) -> usize {
    split(text, names, false)
        .iter()
        .filter(|part| matches!(part, Part::Key(_)))
        .count()
}

/// An instruction laid out with room for its keycaps.
pub(crate) struct Hint {
    pub(crate) galley: Arc<egui::Galley>,
    keys: Vec<(usize, usize)>,
}

impl Hint {
    pub(crate) fn new(
        ui: &egui::Ui,
        text: &str,
        font: FontId,
        key_font: FontId,
        ink: Color32,
        width: f32,
        max_rows: usize,
    ) -> Self {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = width;
        job.wrap.max_rows = max_rows;
        let mut keys = Vec::new();
        let mut at = 0;
        let mut space = 0.;
        for part in parts(ui.ctx(), text).iter() {
            let (text, font) = match part {
                Part::Text(text) => (text, &font),
                Part::Key(text) => {
                    keys.push((at, at + text.chars().count()));
                    space += CAP_PADDING;
                    (text, &key_font)
                }
            };
            job.append(
                text,
                space,
                TextFormat {
                    valign: egui::Align::Center,
                    line_height: Some(ROW_HEIGHT),
                    ..TextFormat::simple(font.clone(), ink)
                },
            );
            at += text.chars().count();
            space = if matches!(part, Part::Key(_)) {
                CAP_PADDING
            } else {
                0.
            };
        }
        Self {
            galley: ui.fonts_mut(|fonts| fonts.layout_job(job)),
            keys,
        }
    }

    /// Keycap shapes behind the text, for a galley painted at `origin`.
    pub(crate) fn keycaps(&self, origin: egui::Pos2, fill: Color32) -> Vec<egui::Shape> {
        let mut keys = self.keys.iter().peekable();
        let mut at = 0;
        let mut caps = Vec::with_capacity(self.keys.len());
        for row in &self.galley.rows {
            let end = at + row.glyphs.len();
            // A key split by a line break or cut off by the row limit has no keycap.
            while let Some(&(first, last)) = keys.next_if(|key| key.0 < end) {
                if last <= end {
                    let left = row.glyphs[first - at].pos.x;
                    let last = &row.glyphs[last - 1 - at];
                    let cap = Rect::from_x_y_ranges(
                        left..=last.pos.x + last.advance_width,
                        row.rect().y_range(),
                    );
                    let cap = Rect::from_center_size(
                        cap.center() + egui::vec2(row.pos.x, 0.),
                        egui::vec2(cap.width() + 2. * (CAP_PADDING - 1.), CAP_HEIGHT),
                    );
                    caps.push(egui::Shape::rect_filled(
                        cap.translate(origin.to_vec2()),
                        4,
                        fill,
                    ));
                }
            }
            at = end;
        }
        caps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &str = "Enter|Esc|Escape|Shift|V|↑|↓";

    fn keys(text: &str, names: &str, mac: bool) -> Vec<String> {
        split(text, names, mac)
            .into_iter()
            .filter_map(|part| match part {
                Part::Key(key) => Some(key),
                Part::Text(_) => None,
            })
            .collect()
    }

    #[test]
    fn keys_are_whole_words_and_the_longest_name_wins() {
        assert_eq!(
            keys("Type length + Enter · Escape to stop", NAMES, false),
            ["Enter", "Escape"]
        );
        assert_eq!(
            keys("Shift-click · ↑ ↓ browse", NAMES, false),
            ["Shift", "↑", "↓"]
        );
        assert_eq!(keys("View · Entered · eV", NAMES, false), [""; 0]);
        assert_eq!(
            keys("输入弦长并回车 · 按 Esc 键取消", "回车|Esc", false),
            ["回车", "Esc"]
        );
    }

    #[test]
    fn the_command_modifier_follows_the_platform() {
        let undo = "Drag to erase · Ctrl / ⌘ Z to undo";
        assert_eq!(keys(undo, NAMES, true), ["⌘Z"]);
        assert_eq!(keys(undo, NAMES, false), ["Ctrl+Z"]);
        let hold = "Release Ctrl / ⌘ to resume";
        assert_eq!(keys(hold, NAMES, true), ["⌘"]);
        assert_eq!(keys(hold, NAMES, false), ["Ctrl"]);
    }
}
