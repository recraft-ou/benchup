//! Print layout for the customer-facing Quote sheet.
use super::*;

const WIDTH: f64 = RIGHT - LEFT;
const MUTED: &str = "0.41 0.44 0.49";
const RULE: &str = "0.80 0.82 0.78";
const ACCENT: &str = "0.68 0.22 0.16";
const GAP: f64 = 20.;

/// The preview and worker print the same customer-facing lines and rounded totals.
#[derive(serde::Serialize, serde::Deserialize, Default)]
pub(crate) struct Quote {
    pub name: String,
    pub reference: String,
    pub client: String,
    pub issuer: String,
    pub description: String,
    pub rows: Vec<[String; 3]>,
    pub totals: Vec<[String; 2]>,
    pub terms: Vec<[String; 2]>,
    pub notes: String,
    pub warning: String,
    pub currency: String,
    #[serde(default)]
    pub image_requested: bool,
    pub image: Option<([u32; 2], Vec<u8>)>,
}

#[derive(Clone, Copy)]
struct Style {
    size: f64,
    leading: f64,
    color: &'static str,
    bold: bool,
}

const BODY: Style = Style {
    size: 10.5,
    leading: 15.,
    color: INK,
    bold: false,
};
const SMALL: Style = Style {
    size: 9.5,
    leading: 13.,
    color: MUTED,
    bold: false,
};
const CAPTION: Style = Style {
    size: 8.5,
    leading: 13.,
    color: MUTED,
    bold: true,
};
const TITLE: Style = Style {
    size: 16.,
    leading: 22.,
    color: INK,
    bold: true,
};
const TOTAL: Style = Style {
    size: 15.,
    leading: 21.,
    color: INK,
    bold: true,
};

struct Line {
    text: String,
    style: Style,
}

struct Column {
    x: f64,
    width: f64,
    right_aligned: bool,
    lines: Vec<Line>,
}

impl Column {
    fn new(x: f64, width: f64) -> Self {
        Self {
            x,
            width,
            right_aligned: false,
            lines: Vec::new(),
        }
    }

    fn right(mut self) -> Self {
        self.right_aligned = true;
        self
    }

    fn push(&mut self, pdf: &Pdf<'_>, value: &str, style: Style) {
        self.lines.extend(
            pdf.wrap(value, self.width, style.size)
                .into_iter()
                .map(|text| Line { text, style }),
        );
    }

    fn caption(&mut self, pdf: &Pdf<'_>, value: &str) {
        self.push(pdf, &value.to_uppercase(), CAPTION);
    }

    fn height(&self) -> f64 {
        self.lines.iter().map(|line| line.style.leading).sum()
    }
}

fn value(text: &str) -> &str {
    if text.is_empty() { "—" } else { text }
}

fn height(columns: &[Column]) -> f64 {
    columns.iter().map(Column::height).fold(0., f64::max)
}

fn rule(pdf: &mut Pdf<'_>, left: f64, right: f64, color: &str) {
    let y = pdf.y;
    let _ = writeln!(
        pdf.page,
        "q {color} RG 0.65 w {left:.2} {y:.2} m {right:.2} {y:.2} l S Q"
    );
}

fn draw_columns(
    pdf: &mut Pdf<'_>,
    columns: &[Column],
    capacity: f64,
    repeat: impl Fn(&mut Pdf<'_>),
) {
    let whole = height(columns);
    if whole <= capacity && pdf.y - whole < BOTTOM {
        pdf.new_page();
        repeat(pdf);
    }
    let mut positions = vec![0; columns.len()];
    loop {
        let mut bottom = pdf.y;
        let mut more = false;
        for (column, pos) in columns.iter().zip(&mut positions) {
            let mut top = pdf.y;
            while let Some(Line { text, style }) = column.lines.get(*pos) {
                if top - style.leading < BOTTOM {
                    more = true;
                    break;
                }
                let x = if column.right_aligned {
                    column.x + column.width - pdf.width(text, style.size)
                } else {
                    column.x
                };
                let y = top - style.size;
                if style.bold {
                    pdf.bold_text_color(x, y, style.size, text, style.color);
                } else {
                    pdf.text_color(x, y, style.size, text, style.color);
                }
                top -= style.leading;
                *pos += 1;
            }
            bottom = bottom.min(top);
        }
        pdf.y = bottom;
        if !more {
            break;
        }
        pdf.new_page();
        repeat(pdf);
    }
}

fn labelled(pdf: &Pdf<'_>, fields: &[(&str, &str)]) -> Vec<Column> {
    let count = fields.len() as f64;
    let width = (WIDTH - (count - 1.) * GAP) / count;
    fields
        .iter()
        .enumerate()
        .map(|(i, (label, text))| {
            let mut column = Column::new(LEFT + i as f64 * (width + GAP), width);
            column.caption(pdf, label);
            column.push(pdf, value(text), BODY);
            column
        })
        .collect()
}

pub(crate) fn render_quote(q: &Quote) -> Result<Vec<u8>, String> {
    let mut text = vec![
        q.name.as_str(),
        &q.reference,
        &q.client,
        &q.issuer,
        &q.description,
        &q.notes,
        &q.warning,
    ];
    text.extend(
        q.rows
            .iter()
            .flatten()
            .chain(q.totals.iter().flatten())
            .chain(q.terms.iter().flatten())
            .map(String::as_str),
    );
    // The full title is printed alongside the project description. Keep the
    // repeating header compact even when a project has an unusually long name.
    let header_name = q
        .name
        .char_indices()
        .nth(160)
        .map(|(end, _)| format!("{}…", &q.name[..end]));
    render_document(
        header_name.as_deref().unwrap_or(&q.name),
        tr!("estimate_page.quote"),
        "",
        text,
        |pdf| {
            let page_height = pdf.y - BOTTOM;
            let mut reference = Column::new(LEFT + WIDTH / 2., WIDTH / 2.).right();
            reference.push(pdf, value(&q.reference), SMALL);
            draw_columns(pdf, &[reference], page_height, |_| {});
            pdf.y -= 8.;
            let contacts = labelled(
                pdf,
                &[
                    (tr!("quote.prepared"), q.client.as_str()),
                    (tr!("quote.from"), q.issuer.as_str()),
                ],
            );
            draw_columns(pdf, &contacts, page_height, |_| {});
            pdf.y -= 7.;
            rule(pdf, LEFT, RIGHT, RULE);
            pdf.y -= 13.;

            draw_project(pdf, q, page_height);
            draw_items(pdf, q, page_height);
            draw_totals(pdf, q, page_height);

            // Quote sheets supply validity, lead time and payment terms in this order.
            for group in q.terms.chunks(3) {
                let fields: Vec<_> = group
                    .iter()
                    .map(|[label, value]| (label.as_str(), value.as_str()))
                    .collect();
                let terms = labelled(pdf, &fields);
                let needed = height(&terms) + 10.;
                pdf.ensure(if needed <= page_height {
                    needed
                } else {
                    10. + CAPTION.leading + BODY.leading
                });
                rule(pdf, LEFT, RIGHT, RULE);
                pdf.y -= 10.;
                draw_columns(pdf, &terms, page_height - 10., |_| {});
            }
            if !q.notes.is_empty() {
                pdf.y -= 10.;
                let mut notes = Column::new(LEFT, WIDTH);
                notes.push(pdf, &q.notes, BODY);
                draw_columns(pdf, &[notes], page_height, |_| {});
            }
            let signature_width = (WIDTH - GAP) / 2.;
            let signatures = [tr!("quote.accepted"), tr!("quote.date")]
                .into_iter()
                .enumerate()
                .map(|(i, label)| {
                    let mut column =
                        Column::new(LEFT + i as f64 * (signature_width + GAP), signature_width);
                    column.caption(pdf, label);
                    column
                })
                .collect::<Vec<_>>();
            pdf.ensure(34. + height(&signatures));
            pdf.y -= 30.;
            for column in &signatures {
                rule(pdf, column.x, column.x + signature_width, RULE);
            }
            pdf.y -= 4.;
            draw_columns(pdf, &signatures, page_height, |_| {});
        },
    )
}

fn draw_project(pdf: &mut Pdf<'_>, q: &Quote, page_height: f64) {
    let image = q.image.as_ref().filter(|([w, h], pixels)| {
        *w > 0
            && *h > 0
            && (*w as usize)
                .checked_mul(*h as usize)
                .and_then(|count| count.checked_mul(3))
                == Some(pixels.len())
    });
    let image_width = WIDTH * 0.33;
    let image_height = image_width * 150. / 220.;
    let description_x = if q.image_requested || image.is_some() {
        LEFT + image_width + GAP
    } else {
        LEFT
    };
    let mut description = Column::new(description_x, RIGHT - description_x);
    description.push(pdf, &q.name, TITLE);
    if !q.description.is_empty() {
        description.push(pdf, &q.description, BODY);
    }
    let has_image_space = description_x > LEFT;
    let height = description
        .height()
        .max(if has_image_space { image_height } else { 0. });
    // Reserve the whole intro when it fits, or enough room to show the render
    // before the description flows onto the next page.
    pdf.ensure(if height <= page_height {
        height
    } else {
        image_height
    });
    let top = pdf.y;
    let page = pdf.pages.len();
    if let Some(([w, h], pixels)) = image {
        let scale = (image_width / f64::from(*w)).min(image_height / f64::from(*h));
        let width = f64::from(*w) * scale;
        let height = f64::from(*h) * scale;
        let x = LEFT + (image_width - width) / 2.;
        let y = top - (image_height + height) / 2.;
        let _ = writeln!(
            pdf.page,
            "q {width:.2} 0 0 {height:.2} {x:.2} {y:.2} cm BI /W {w} /H {h} /BPC 8 /CS /RGB /F /AHx ID"
        );
        for byte in pixels {
            let _ = write!(pdf.page, "{byte:02X}");
        }
        pdf.page.push_str(">\nEI Q\n");
    } else if q.image_requested {
        let mut unavailable = Column::new(LEFT, image_width);
        unavailable.push(pdf, tr!("quote.render_error"), SMALL);
        pdf.y -= (image_height - unavailable.height()).max(0.) / 2.;
        draw_columns(pdf, &[unavailable], page_height, |_| {});
        pdf.y = top;
    }
    if has_image_space {
        pdf.y -= (image_height - description.height()).max(0.) / 2.;
    }
    draw_columns(pdf, &[description], page_height, |_| {});
    if has_image_space && pdf.pages.len() == page {
        pdf.y = pdf.y.min(top - image_height);
    }
    pdf.y -= 14.;
}

fn amount_columns(left: f64, amount_share: f64) -> [Column; 2] {
    let width = RIGHT - left;
    let amount = width * amount_share;
    [
        Column::new(left, width - amount - GAP),
        Column::new(RIGHT - amount, amount).right(),
    ]
}

fn draw_items(pdf: &mut Pdf<'_>, q: &Quote, page_height: f64) {
    let mut headers = amount_columns(LEFT, 0.26);
    headers[0].caption(pdf, tr!("quote.description"));
    headers[1].caption(pdf, &tr!("estimate_pdf.amount", &q.currency));
    let header_height = height(&headers) + 16.;
    let capacity = page_height - header_height;
    let header = |pdf: &mut Pdf<'_>| {
        pdf.y -= 9.;
        draw_columns(pdf, &headers, page_height, |_| {});
        rule(pdf, LEFT, RIGHT, INK);
        pdf.y -= 7.;
    };
    let measure = |pdf: &Pdf<'_>, [name, detail, amount]: &[String; 3]| {
        let mut columns = amount_columns(LEFT, 0.26);
        columns[0].push(pdf, name, BODY);
        if !detail.is_empty() {
            columns[0].push(pdf, detail, SMALL);
        }
        columns[1].push(pdf, amount, BODY);
        columns
    };
    let first = q
        .rows
        .first()
        .map(|row| height(&measure(pdf, row)))
        .unwrap_or(0.);
    pdf.ensure(
        header_height
            + if first <= capacity {
                first
            } else {
                BODY.leading
            },
    );
    rule(pdf, LEFT, RIGHT, RULE);
    header(pdf);
    for row in &q.rows {
        draw_columns(pdf, &measure(pdf, row), capacity, header);
        pdf.y -= 2.;
        rule(pdf, LEFT, RIGHT, RULE);
        pdf.y -= 7.;
    }
    if !q.warning.is_empty() {
        let mut warning = Column::new(LEFT, WIDTH);
        warning.push(
            pdf,
            &q.warning,
            Style {
                bold: true,
                color: ACCENT,
                ..BODY
            },
        );
        draw_columns(pdf, &[warning], page_height, |_| {});
    }
    pdf.y -= 8.;
}

fn draw_totals(pdf: &mut Pdf<'_>, q: &Quote, page_height: f64) {
    let left = RIGHT - WIDTH * 0.43;
    let totals: Vec<_> = q
        .totals
        .iter()
        .enumerate()
        .map(|(index, [label, amount])| {
            let grand_total = index == q.totals.len() - 1;
            let style = if grand_total { TOTAL } else { BODY };
            let mut columns = amount_columns(left, 0.55);
            columns[0].push(pdf, label, style);
            columns[1].push(pdf, amount, style);
            (grand_total, columns)
        })
        .collect();
    let needed = totals
        .iter()
        .map(|(_, columns)| height(columns))
        .sum::<f64>()
        + 8.;
    if needed <= page_height {
        pdf.ensure(needed);
    }
    for (grand_total, columns) in totals {
        if grand_total {
            let row = height(&columns) + 8.;
            if row <= page_height {
                pdf.ensure(row);
            }
            pdf.y -= 2.;
            rule(pdf, left, RIGHT, INK);
            pdf.y -= 6.;
        }
        draw_columns(pdf, &columns, page_height, |_| {});
    }
    pdf.y -= 13.;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_layout_preserves_optional_images_and_paginates_long_items() {
        let pixels: Vec<u8> = (0..150)
            .flat_map(|y| {
                (0..220).flat_map(move |x| {
                    if (27..193).contains(&x) && (45..106).contains(&y) {
                        [154, 115, 81]
                    } else {
                        [250, 251, 247]
                    }
                })
            })
            .collect();
        let mut quote = Quote {
            name: "Walnut entry bench".into(),
            reference: "Q-2026-014".into(),
            client: "Marta Ruiz\nmarta@example.com".into(),
            issuer: "The Wood Workshop\nhello@workshop.example".into(),
            description: "A white oak base with a black walnut top and birch plywood shelf. Finished with two coats of matte hardwax oil.".into(),
            rows: [
                ["Materials", "White oak, black walnut, birch plywood", "CAD 177.00"],
                ["Joinery", "Mortise and tenon", "CAD 614.00"],
                ["Sanding and finishing", "Two coats of hardwax oil", "CAD 179.00"],
            ].map(|row| row.map(str::to_owned)).into(),
            totals: [
                ["Subtotal", "CAD 970.00"],
                ["VAT 21 %", "CAD 203.70"],
                ["Total", "CAD 1,173.70"],
            ].map(|row| row.map(str::to_owned)).into(),
            terms: [
                ["Valid until", "21 December 2026"],
                ["Lead time", "Two weeks from deposit"],
                ["Payment terms", "40% deposit, balance on delivery"],
            ].map(|row| row.map(str::to_owned)).into(),
            notes: "Dimensions and materials are shown in the drawings.".into(),
            currency: "CAD".into(),
            image_requested: true,
            image: Some(([220, 150], pixels)),
            ..Quote::default()
        };
        let sample = render_quote(&quote).unwrap();
        let pdf = String::from_utf8_lossy(&sample);
        assert_eq!(pdf.matches("/Type /Page ").count(), 1);
        assert!(pdf.contains("BI /W 220 /H 150"));
        assert!(pdf.contains("/Logo Do"));

        quote.image_requested = false;
        quote.image = None;
        let single_row = [quote.name.clone(), "".into(), "CAD 970.00".into()];
        let original_rows = std::mem::replace(&mut quote.rows, vec![single_row]);
        let single = render_quote(&quote).unwrap();
        let pdf = String::from_utf8_lossy(&single);
        assert_eq!(pdf.matches("/Type /Page ").count(), 1);
        assert!(!pdf.contains(" BI "));

        quote.rows = original_rows;
        quote.rows[0][1] = "Long scope detail. ".repeat(420);
        let long = render_quote(&quote).unwrap();
        let pdf = String::from_utf8_lossy(&long);
        let pages = pdf.matches("/Type /Page ").count();
        assert!(pages > 1);
        assert_eq!(pdf.matches("/Logo Do").count(), pages);
        if let Some(dir) = std::env::var_os("BENCHUP_PDF_QA_DIR") {
            let dir = std::path::Path::new(&dir);
            std::fs::create_dir_all(dir).unwrap();
            for (name, bytes) in [
                ("quote.pdf", sample),
                ("quote-single.pdf", single),
                ("quote-long.pdf", long),
            ] {
                std::fs::write(dir.join(name), bytes).unwrap();
            }
        }

        quote.name = "Workshop cabinet ".repeat(120);
        quote.rows.clear();
        assert!(render_quote(&quote).is_ok());
    }
}
