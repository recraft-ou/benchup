use super::*;
use egui::Color32;

const WIDTH: f64 = RIGHT - LEFT;
const MUTED: &str = "0.34 0.36 0.34";
const TINT: &str = "0.96 0.95 0.93";
const RULE: &str = "0.87 0.86 0.83";
const ACCENT: &str = "0.67 0.22 0.16";
const CELL_PAD: f64 = 8.;
const LINE: f64 = 13.;
const ROW_PAD: f64 = 4.;
const MIN_ROW: f64 = LINE + 2. * ROW_PAD;

pub(crate) struct Breakdown<'a> {
    pub name: &'a str,
    pub summary: Option<BreakdownSummary>,
    pub sections: Vec<BreakdownSection>,
    pub notes: Vec<String>,
}

pub(crate) struct BreakdownSummary {
    pub cards: [(&'static str, String, String); 4],
    pub prices: [(&'static str, String); 3],
    pub work: String,
    pub stages: Vec<(String, Color32, f64)>,
    pub drivers: Vec<(f64, String)>,
}

pub(crate) struct BreakdownSection {
    title: &'static str,
    color: Color32,
    subtotal: String,
    columns: [String; 6],
    rows: Vec<[String; 6]>,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

impl BreakdownSection {
    pub(crate) fn new(
        title: &'static str,
        color: Color32,
        subtotal: String,
        columns: [String; 6],
        rows: impl IntoIterator<Item = [String; 6]>,
    ) -> Self {
        Self {
            title,
            color,
            subtotal,
            columns,
            rows: rows.into_iter().collect(),
            before: Vec::new(),
            after: Vec::new(),
        }
    }
}

pub(crate) fn render_breakdown(report: &Breakdown<'_>) -> Result<Vec<u8>, String> {
    let mut text = vec![report.name];
    if let Some(summary) = &report.summary {
        text.push(&summary.work);
        for (label, value, detail) in &summary.cards {
            text.extend([*label, value.as_str(), detail.as_str()]);
        }
        for (label, value) in &summary.prices {
            text.extend([*label, value.as_str()]);
        }
        text.extend(summary.stages.iter().map(|(label, _, _)| label.as_str()));
        text.extend(summary.drivers.iter().map(|(_, note)| note.as_str()));
    }
    for section in &report.sections {
        text.extend([section.title, section.subtotal.as_str()]);
        text.extend(section.columns.iter().map(String::as_str));
        text.extend(section.rows.iter().flatten().map(String::as_str));
        text.extend(
            section
                .before
                .iter()
                .chain(&section.after)
                .map(String::as_str),
        );
    }
    text.extend(report.notes.iter().map(String::as_str));
    render_document(
        report.name,
        tr!("estimate_page.breakdown"),
        tr!("estimate_pdf.benchup_planning_estimate_verify_before_purchasing"),
        text,
        |pdf| {
            let page_top = pdf.y;
            if let Some(summary) = &report.summary {
                draw_cards(pdf, &summary.cards);
                draw_prices(pdf, &summary.prices);
                draw_stages(pdf, summary);
            } else {
                pdf.heading(tr!("time_estimates.no_estimates_yet"));
                pdf.note(tr!(
                    "time_estimates.draw_or_import_parts_to_estimate_time_and"
                ));
            }
            for section in &report.sections {
                draw_section(pdf, section, page_top);
            }
            for note in &report.notes {
                pdf.paragraph(note, 8.5);
            }
        },
    )
}

fn fill(pdf: &mut Pdf<'_>, x: f64, y: f64, width: f64, height: f64, color: &str) {
    let _ = writeln!(
        pdf.page,
        "q {color} rg {x:.2} {y:.2} {width:.2} {height:.2} re f Q"
    );
}

fn rule(pdf: &mut Pdf<'_>, y: f64) {
    let _ = writeln!(
        pdf.page,
        "q {RULE} RG 0.5 w {LEFT} {y:.2} m {RIGHT} {y:.2} l S Q"
    );
}

fn rgb(color: Color32) -> String {
    let [r, g, b, _] = color.to_array().map(|channel| f64::from(channel) / 255.);
    format!("{r:.4} {g:.4} {b:.4}")
}

fn draw_cards(pdf: &mut Pdf<'_>, cards: &[(&str, String, String); 4]) {
    let gap = 8.;
    let width = (WIDTH - 3. * gap) / 4.;
    let content = cards.each_ref().map(|(label, value, detail)| {
        [
            pdf.wrap(label, width - 20., 9.),
            pdf.wrap(value, width - 20., 17.),
            pdf.wrap(detail, width - 20., 8.5),
        ]
    });
    let steps = [12., 21., 11.];
    let bands = std::array::from_fn::<_, 3, _>(|index| {
        let lines = content
            .iter()
            .map(|card| card[index].len())
            .max()
            .unwrap_or(1);
        lines as f64 * steps[index] + 3.
    });
    let height = bands.iter().sum::<f64>() + 19.;
    pdf.ensure(height);
    for (index, card) in content.iter().enumerate() {
        let x = LEFT + index as f64 * (width + gap);
        fill(pdf, x, pdf.y - height, width, height, TINT);
        let mut top = pdf.y - 11.;
        for (band, lines) in card.iter().enumerate() {
            let (size, color) = [(9., MUTED), (17., INK), (8.5, MUTED)][band];
            for (index, line) in lines.iter().enumerate() {
                let y = top - size - index as f64 * steps[band];
                if band == 1 {
                    pdf.bold_text_color(x + 10., y, size, line, color);
                } else {
                    pdf.text_color(x + 10., y, size, line, color);
                }
            }
            top -= bands[band];
        }
    }
    pdf.y -= height + 10.;
}

fn draw_prices(pdf: &mut Pdf<'_>, prices: &[(&str, String); 3]) {
    let width = WIDTH / 3.;
    let lines = prices
        .each_ref()
        .map(|(label, value)| pdf.wrap(&format!("{label} · {value}"), width - 16., 9.));
    let count = lines.iter().map(Vec::len).max().unwrap_or(1);
    pdf.ensure(count as f64 * LINE + 10.);
    for (column, lines) in lines.iter().enumerate() {
        for (index, line) in lines.iter().enumerate() {
            pdf.text_color(
                LEFT + column as f64 * width + 8.,
                pdf.y - 9. - index as f64 * LINE,
                9.,
                line,
                MUTED,
            );
        }
    }
    pdf.y -= count as f64 * LINE + 13.;
}

fn draw_stages(pdf: &mut Pdf<'_>, summary: &BreakdownSummary) {
    let x = LEFT + 10.;
    let width = WIDTH - 20.;
    let stages: Vec<_> = summary
        .stages
        .iter()
        .filter(|(_, _, minutes)| *minutes > 0.)
        .collect();
    let chip_width = width / stages.len().max(1) as f64;
    let legend: Vec<_> = stages
        .iter()
        .map(|(label, _, _)| pdf.wrap(label, chip_width - 15., 9.))
        .collect();
    let empty = pdf.wrap(tr!("time_estimates.no_finishing_tasks"), width, 9.);
    let legend_lines = legend.iter().map(Vec::len).max().unwrap_or(empty.len());
    let height = 55. + legend_lines as f64 * LINE;
    pdf.ensure(height);
    fill(pdf, LEFT, pdf.y - height, WIDTH, height, TINT);
    pdf.bold_text_color(x, pdf.y - 18., 10., tr!("estimate_page.stages"), INK);
    pdf.text(
        RIGHT - 10. - pdf.width(&summary.work, 10.),
        pdf.y - 18.,
        10.,
        &summary.work,
    );
    let bar = pdf.y - 39.;
    fill(pdf, x, bar, width, 9., RULE);
    let total: f64 = stages.iter().map(|(_, _, minutes)| minutes).sum();
    let mut bar_x = x;
    for (index, ((_, color, minutes), lines)) in stages.iter().zip(legend).enumerate() {
        let color = rgb(*color);
        let segment = width * minutes / total;
        fill(pdf, bar_x, bar, segment, 9., &color);
        bar_x += segment;
        let chip_x = x + chip_width * index as f64;
        fill(pdf, chip_x, bar - 16., 6., 6., &color);
        for (index, line) in lines.iter().enumerate() {
            pdf.text(chip_x + 10., bar - 16. - index as f64 * LINE, 9., line);
        }
    }
    if stages.is_empty() {
        for (index, line) in empty.iter().enumerate() {
            pdf.text_color(x, bar - 16. - index as f64 * LINE, 9., line, MUTED);
        }
    }
    pdf.y -= height;
    if !summary.drivers.is_empty() {
        pdf.ensure(36.);
        pdf.bold_text_color(x, pdf.y - 16., 10., tr!("estimate_page.drivers"), INK);
        pdf.y -= 24.;
        for (percent, note) in &summary.drivers {
            for (index, line) in pdf.wrap(note, width - 45., 9.).iter().enumerate() {
                pdf.ensure(LINE);
                if index == 0 {
                    pdf.bold_text_color(x, pdf.y - 9., 9., &format!("{percent:.0} %"), ACCENT);
                }
                pdf.text(x + 45., pdf.y - 9., 9., line);
                pdf.y -= LINE;
            }
        }
    }
    pdf.y -= 14.;
}

fn draw_section(pdf: &mut Pdf<'_>, section: &BreakdownSection, page_top: f64) {
    let widths = BREAKDOWN_COLUMN_WEIGHTS.map(|weight| WIDTH * f64::from(weight) / 100.);
    let headers: Vec<_> = section
        .columns
        .iter()
        .zip(&widths)
        .map(|(label, width)| pdf.wrap(label, width - 2. * CELL_PAD, 8.5))
        .collect();
    let header_lines = headers.iter().map(Vec::len).max().unwrap_or(1);

    let title = pdf.wrap(section.title, WIDTH * 0.62 - 18., 13.);
    let continued = tr!("estimate_pdf.continued", group = section.title);
    let continued = pdf.wrap(&continued, WIDTH * 0.62 - 18., 13.);
    let subtotal = pdf.wrap(&section.subtotal, WIDTH * 0.38, 10.);
    let heading_height = |title: &[String]| 10. + 16. * title.len().max(subtotal.len()) as f64;
    let before_lines: usize = section
        .before
        .iter()
        .map(|text| pdf.wrap(text, WIDTH, 9.).len())
        .sum();
    let before_height = before_lines as f64 * 14. + section.before.len() as f64 * 5.;
    let header_height = row_height(header_lines);
    let heading = |pdf: &mut Pdf<'_>, title: &[String]| {
        let y = pdf.y - 13.;
        fill(pdf, LEFT, y + 1., 7., 7., &rgb(section.color));
        for (index, line) in title.iter().enumerate() {
            pdf.bold_text_color(LEFT + 13., y - index as f64 * 16., 13., line, INK);
        }
        for (index, line) in subtotal.iter().enumerate() {
            pdf.bold_text_color(
                RIGHT - pdf.width(line, 10.),
                y - index as f64 * 16.,
                10.,
                line,
                INK,
            );
        }
        pdf.y -= heading_height(title);
    };

    let measure = |pdf: &Pdf<'_>, row: &[String]| -> Vec<Vec<String>> {
        row.iter()
            .zip(&widths)
            .map(|(cell, width)| pdf.wrap(cell, width - 2. * CELL_PAD, 9.5))
            .collect()
    };
    let mut opening_height = heading_height(&title) + before_height;
    if let Some(first) = section.rows.first() {
        opening_height += header_height;
        let first_height = row_height(line_count(&measure(pdf, first)));
        let capacity = page_top - BOTTOM - opening_height;
        opening_height += if first_height <= capacity {
            first_height
        } else {
            MIN_ROW
        };
    }
    pdf.ensure(opening_height);
    heading(pdf, &title);
    for note in &section.before {
        pdf.paragraph(note, 9.);
    }
    if !section.rows.is_empty() {
        draw_row(pdf, &headers, &widths, 0..header_lines, true);
        let continuation_capacity = page_top - BOTTOM - heading_height(&continued) - header_height;
        for (index, row) in section.rows.iter().enumerate() {
            let cells = measure(pdf, row);
            let count = line_count(&cells);
            let height = row_height(count);
            let keep_together = index > 0 && height <= continuation_capacity;
            let mut start = 0;
            while start < count {
                let required = if keep_together { height } else { MIN_ROW };
                if pdf.y - required < BOTTOM {
                    pdf.new_page();
                    heading(pdf, &continued);
                    draw_row(pdf, &headers, &widths, 0..header_lines, true);
                }
                let available = ((pdf.y - BOTTOM - 2. * ROW_PAD) / LINE).floor().max(1.) as usize;
                let end = (start + available).min(count);
                draw_row(pdf, &cells, &widths, start..end, false);
                start = end;
            }
        }
        if !section.after.is_empty() {
            pdf.y -= 15.;
        }
    }
    for note in &section.after {
        pdf.paragraph(note, 8.5);
    }
    pdf.y -= 12.;
}

fn line_count(cells: &[Vec<String>]) -> usize {
    cells.iter().map(Vec::len).max().unwrap_or(1)
}

fn row_height(lines: usize) -> f64 {
    lines as f64 * LINE + 2. * ROW_PAD
}

fn draw_row(
    pdf: &mut Pdf<'_>,
    cells: &[Vec<String>],
    widths: &[f64],
    lines: std::ops::Range<usize>,
    header: bool,
) {
    let height = row_height(lines.len());
    let bottom = pdf.y - height;
    let (size, color) = if header { (8.5, MUTED) } else { (9.5, INK) };
    if header {
        fill(pdf, LEFT, bottom, WIDTH, height, TINT);
    }
    let mut x = LEFT;
    for (column, (cell, width)) in cells.iter().zip(widths).enumerate() {
        let count = lines.end.min(cell.len()).saturating_sub(lines.start);
        let top = pdf.y - ROW_PAD - (lines.len() - count) as f64 * LINE / 2.;
        for (index, line) in cell.iter().skip(lines.start).take(count).enumerate() {
            let left = if column == 0 {
                x + CELL_PAD
            } else {
                x + width - CELL_PAD - pdf.width(line, size)
            };
            pdf.text_color(left, top - 9.5 - index as f64 * LINE, size, line, color);
        }
        x += width;
    }
    rule(pdf, bottom);
    pdf.y = bottom;
}
