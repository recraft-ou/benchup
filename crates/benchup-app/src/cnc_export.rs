//! External CAM exchange. Only complete, verified parts produce machine geometry.
use super::{Job, Operation, Part, layout};
use benchup_core::{DVec2, cnc_plan::Plan};

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Format {
    #[default]
    Both,
    Dxf,
    Svg,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Output {
    pub by_sheet: bool,
    pub format: Format,
    pub reports: bool,
}
impl Default for Output {
    fn default() -> Self {
        Self {
            by_sheet: true,
            format: Format::Both,
            reports: true,
        }
    }
}
impl Output {
    pub fn files(self, stem: &str) -> Vec<String> {
        let mut names = vec![];
        if self.format != Format::Dxf {
            names.push(format!("{stem}.svg"));
        }
        if self.format != Format::Svg {
            names.push(format!("{stem}.dxf"));
        }
        names
    }
}

use crate::cutting_plan::Pdf;
use benchup_core::tr;
use std::{
    collections::BTreeMap,
    fmt::Write,
    io::{Cursor, Write as _},
};

fn number(x: f64) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

impl Operation {
    fn layer(&self) -> String {
        format!("A_{:?}_D{}mm", self.role, number(self.depth)).to_ascii_uppercase()
    }
    pub fn description(&self) -> String {
        let mut s = format!("{} · {} mm", self.role.label(), number(self.depth));
        if let Some((p, d)) = self.circle {
            write!(s, " · Ø{} ({} , {})", number(d), number(p.x), number(p.y)).unwrap();
        }
        s
    }
}

impl Part {
    pub fn dimensions(&self) -> String {
        format!(
            "{} × {} × {} mm",
            number(self.size.x),
            number(self.size.y),
            number(self.size.z)
        )
    }
    pub(super) fn vectors(&self) -> Option<(String, String)> {
        if !self.ready() {
            return None;
        }
        Some(vectors(
            self.size.truncate(),
            self.operations
                .iter()
                .enumerate()
                .map(|(i, op)| (format!("{}-{}", self.id, i + 1), op)),
        ))
    }
}

fn vectors<'a>(
    size: DVec2,
    operations: impl Iterator<Item = (String, &'a Operation)>,
) -> (String, String) {
    let (w, h) = (number(size.x), number(size.y));
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}" fill="none" stroke="black" stroke-width="0.1">"#
    );
    let mut dxf = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n5\n10\n100\nAcDbSymbolTable\n",
    );
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (id, op) in operations {
        groups.entry(op.layer()).or_default().push((id, op));
    }
    writeln!(dxf, "70\n{}", groups.len() + 1).unwrap();
    for layer in std::iter::once("0").chain(groups.keys().map(String::as_str)) {
        writeln!(dxf,"0\nLAYER\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n{layer}\n70\n0\n62\n7\n6\nCONTINUOUS").unwrap();
    }
    dxf.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    for (layer, ops) in groups {
        writeln!(svg, "<g id=\"{layer}\">").unwrap();
        for (id, op) in ops {
            if let Some((p, d)) = op.circle {
                let (x, y, r) = (number(p.x), number(p.y), number(d / 2.));
                writeln!(
                    svg,
                    r#"<circle id="{id}" cx="{x}" cy="{}" r="{r}"/>"#,
                    number(size.y - p.y)
                )
                .unwrap();
                writeln!(dxf,"0\nCIRCLE\n100\nAcDbEntity\n8\n{layer}\n100\nAcDbCircle\n10\n{x}\n20\n{y}\n30\n0\n40\n{r}").unwrap();
            } else {
                write!(svg, "<path id=\"{id}\" d=\"").unwrap();
                writeln!(
                    dxf,
                    "0\nLWPOLYLINE\n100\nAcDbEntity\n8\n{layer}\n100\nAcDbPolyline\n90\n{}\n70\n1",
                    op.ring.len()
                )
                .unwrap();
                for (j, p) in op.ring.iter().enumerate() {
                    let x = number(p.x);
                    write!(
                        svg,
                        "{}{x} {} ",
                        if j == 0 { "M" } else { "L" },
                        number(size.y - p.y)
                    )
                    .unwrap();
                    writeln!(dxf, "10\n{x}\n20\n{}", number(p.y)).unwrap();
                }
                svg.push_str("Z\"/>\n");
            }
        }
        svg.push_str("</g>\n");
    }
    svg.push_str("</svg>\n");
    dxf.push_str("0\nENDSEC\n0\nEOF\n");
    (svg, dxf)
}

impl Job {
    #[cfg(test)]
    pub fn zip(&self) -> Result<Vec<u8>, String> {
        self.export(
            &Plan::default(),
            [1300., 2500.],
            Output {
                by_sheet: false,
                ..Default::default()
            },
        )
    }

    pub fn export(
        &self,
        plan: &Plan,
        machine: [f64; 2],
        output: Output,
    ) -> Result<Vec<u8>, String> {
        if output.by_sheet
            && (!self.errors.is_empty()
                || !layout::inspect(self, plan, machine).is_empty()
                || layout::included(self, plan).next().is_none())
        {
            return Err(tr!("cnc.blocked").into());
        }
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let mut add = |name: &str, data: &[u8]| -> Result<(), String> {
            zip.start_file(
                name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .map_err(|e| e.to_string())?;
            zip.write_all(data).map_err(|e| e.to_string())
        };
        let mut manifest = serde_json::to_value(self).map_err(|e| e.to_string())?;
        let mut sheets: BTreeMap<usize, Vec<(String, Operation)>> = BTreeMap::new();
        if output.by_sheet {
            manifest["version"] = 2.into();
            manifest["sheets"] = serde_json::to_value(&plan.sheets).map_err(|e| e.to_string())?;
            manifest["margin_mm"] = plan.margin.into();
            manifest["spacing_mm"] = plan.gap.into();
        }
        let mut csv = String::from(
            "part,object,operation,face,role,depth_mm,x_mm,y_mm,diameter_mm,layer,confirmed,exported\r\n",
        );
        let mut pdf = Pdf::new(&self.project, tr!("cnc.title"), false);
        pdf.paragraph(tr!("cnc.lead"), 10.);
        for (id, message) in &self.errors {
            pdf.paragraph(&format!("#{id} {message}"), 10.);
        }
        for (index, p) in self.parts.iter().enumerate() {
            if plan.excluded.contains(&p.id) {
                continue;
            }
            let record = &mut manifest["parts"][index];
            record["exported"] = p.ready().into();
            record["face"] = "A".into();
            let placement = output.by_sheet.then(|| plan.placements[&p.id]);
            let mut mapped = vec![];
            if let Some(at) = placement {
                let index = at.sheet.unwrap();
                let stem = format!("sheets/S{:02}", index + 1);
                record["files"] = serde_json::json!(output.files(&stem));
                record["sheet_index"] = index.into();
                record["offset_mm"] = serde_json::json!([at.x, at.y]);
                record["rotation_deg"] = (at.turns as u16 * 90).into();
                let project = |v| at.project(p.size.truncate(), v);
                for op in &p.operations {
                    let mut op = op.clone();
                    op.ring.iter_mut().for_each(|v| *v = project(*v));
                    op.circle = op.circle.map(|(c, d)| (project(c), d));
                    mapped.push(op);
                }
            } else if let Some((svg, dxf)) = p.vectors() {
                let files = output.files(&format!("parts/{}", p.id));
                for name in &files {
                    add(
                        name,
                        if name.ends_with(".svg") {
                            svg.as_bytes()
                        } else {
                            dxf.as_bytes()
                        },
                    )?;
                }
                record["files"] = serde_json::json!(files);
            }
            pdf.ensure(80.);
            pdf.gap(10.);
            if let Some(a) = placement {
                let f = &plan.sheets[a.sheet.unwrap()];
                pdf.paragraph(
                    &format!(
                        "S{:02}  {} x {} x {} mm    X {}   Y {}    {}°",
                        a.sheet.unwrap() + 1,
                        number(f.width),
                        number(f.height),
                        number(f.thickness),
                        number(a.x),
                        number(a.y),
                        a.turns as u16 * 90
                    ),
                    10.,
                );
            }
            pdf.paragraph(&format!("{}  {}  {}", p.id, p.name, p.dimensions()), 12.);
            pdf.paragraph(
                &format!(
                    "{}  {}  {}",
                    p.material.as_deref().unwrap_or("-"),
                    p.stock_lwt
                        .map(|a| format!("{} x {} x {} mm", a[0], a[1], a[2]))
                        .unwrap_or_default(),
                    if p.ready() {
                        tr!("cnc.ready")
                    } else {
                        tr!("cnc.excluded")
                    }
                ),
                10.,
            );
            pdf.paragraph(
                &format!(
                    "O {:.3}  X {:.4}  Y {:.4}  Z {:.4}",
                    p.origin, p.axes[0], p.axes[1], p.axes[2]
                ),
                9.,
            );
            if !p.angled_faces.is_empty() {
                let units = benchup_core::UnitSettings {
                    length: benchup_core::LengthUnit::Millimeters,
                    ..Default::default()
                };
                pdf.paragraph(&p.footprints(units), 9.);
                pdf.paragraph(&p.source_dimensions(units), 9.);
            }
            if let Some(g) = p.grain_local {
                pdf.paragraph(&format!("{}  {g:.4}", tr!("cnc.grain")), 9.);
            }
            for warning in &p.warnings {
                pdf.paragraph(warning, 10.);
            }
            let operations = if placement.is_some() {
                &mapped
            } else {
                &p.operations
            };
            for (i, op) in operations.iter().enumerate() {
                let layer = op.layer();
                let id = format!("{}-{}", p.id, i + 1);
                record["operations"][i]["id"] = id.clone().into();
                record["operations"][i]["layer"] = layer.clone().into();
                let circle = op
                    .circle
                    .map(|(c, d)| format!("{},{},{}", number(c.x), number(c.y), number(d)))
                    .unwrap_or_else(|| ",,".into());
                writeln!(
                    csv,
                    "{},{},{id},A,{:?},{},{circle},{layer},{},{}\r",
                    p.id,
                    p.object.unwrap_or(0),
                    op.role,
                    number(op.depth),
                    op.confirmed,
                    p.ready()
                )
                .unwrap();
                pdf.paragraph(
                    &format!(
                        "{id}  {}  {}",
                        op.description(),
                        if op.confirmed { "" } else { tr!("cnc.confirm") }
                    ),
                    9.,
                );
            }
            if let Some(a) = placement {
                sheets.entry(a.sheet.unwrap()).or_default().extend(
                    mapped
                        .into_iter()
                        .enumerate()
                        .map(|(i, op)| (format!("{}-{}", p.id, i + 1), op)),
                );
            }
        }
        for (i, ops) in sheets {
            let sheet = &plan.sheets[i];
            let (svg, dxf) = vectors(
                DVec2::new(sheet.width, sheet.height),
                ops.iter().map(|(id, op)| (id.clone(), op)),
            );
            for name in output.files(&format!("sheets/S{:02}", i + 1)) {
                add(
                    &name,
                    if name.ends_with(".svg") {
                        svg.as_bytes()
                    } else {
                        dxf.as_bytes()
                    },
                )?;
            }
        }
        if output.reports {
            if let Some(parts) = manifest["parts"].as_array_mut() {
                parts.retain(|p| {
                    p["id"]
                        .as_str()
                        .is_some_and(|id| !plan.excluded.contains(id))
                });
            }
            add("operations.csv", csv.as_bytes())?;
            add(
                "job.json",
                &serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
            )?;
            add("setup.pdf", &pdf.finish())?;
        }
        zip.finish()
            .map(|w| w.into_inner())
            .map_err(|e| e.to_string())
    }
}
