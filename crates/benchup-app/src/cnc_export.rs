//! External CAM exchange. Only complete, verified parts produce machine geometry.
use super::{Job, Operation, Part};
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
        let (w, h) = (number(self.size.x), number(self.size.y));
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}" fill="none" stroke="black" stroke-width="0.1">"#
        );
        let mut dxf = String::from(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n5\n10\n100\nAcDbSymbolTable\n",
        );
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (index, op) in self.operations.iter().enumerate() {
            groups.entry(op.layer()).or_default().push((index + 1, op));
        }
        writeln!(dxf, "70\n{}", groups.len() + 1).unwrap();
        for layer in std::iter::once("0").chain(groups.keys().map(String::as_str)) {
            writeln!(dxf,"0\nLAYER\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n{layer}\n70\n0\n62\n7\n6\nCONTINUOUS").unwrap();
        }
        dxf.push_str("0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
        for (layer, ops) in groups {
            writeln!(svg, "<g id=\"{layer}\">").unwrap();
            for (i, op) in ops {
                let id = format!("{}-{i}", self.id);
                if let Some((p, d)) = op.circle {
                    let (x, y, r) = (number(p.x), number(p.y), number(d / 2.));
                    writeln!(
                        svg,
                        r#"<circle id="{id}" cx="{x}" cy="{}" r="{r}"/>"#,
                        number(self.size.y - p.y)
                    )
                    .unwrap();
                    writeln!(dxf,"0\nCIRCLE\n100\nAcDbEntity\n8\n{layer}\n100\nAcDbCircle\n10\n{x}\n20\n{y}\n30\n0\n40\n{r}").unwrap();
                } else {
                    write!(svg, "<path id=\"{id}\" d=\"").unwrap();
                    writeln!(dxf,"0\nLWPOLYLINE\n100\nAcDbEntity\n8\n{layer}\n100\nAcDbPolyline\n90\n{}\n70\n1",op.ring.len()).unwrap();
                    for (j, p) in op.ring.iter().enumerate() {
                        let x = number(p.x);
                        write!(
                            svg,
                            "{}{x} {} ",
                            if j == 0 { "M" } else { "L" },
                            number(self.size.y - p.y)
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
        Some((svg, dxf))
    }
}

impl Job {
    pub fn zip(&self) -> Result<Vec<u8>, String> {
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
        let mut csv = String::from(
            "part,object,operation,face,role,depth_mm,x_mm,y_mm,diameter_mm,layer,confirmed,exported\r\n",
        );
        let mut pdf = Pdf::new(&self.project, tr!("cnc.title"), false);
        pdf.paragraph(tr!("cnc.lead"), 10.);
        for (id, message) in &self.errors {
            pdf.paragraph(&format!("#{id} {message}"), 10.);
        }
        for (index, p) in self.parts.iter().enumerate() {
            let record = &mut manifest["parts"][index];
            record["exported"] = p.ready().into();
            record["face"] = "A".into();
            if let Some((svg, dxf)) = p.vectors() {
                let stem = format!("parts/{}", p.id);
                add(&format!("{stem}.svg"), svg.as_bytes())?;
                add(&format!("{stem}.dxf"), dxf.as_bytes())?;
                record["files"] = serde_json::json!([format!("{stem}.svg"), format!("{stem}.dxf")]);
            }
            pdf.ensure(80.);
            pdf.gap(10.);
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
            for (i, op) in p.operations.iter().enumerate() {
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
        }
        add("operations.csv", csv.as_bytes())?;
        add(
            "job.json",
            &serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
        )?;
        add("setup.pdf", &pdf.finish())?;
        zip.finish()
            .map(|w| w.into_inner())
            .map_err(|e| e.to_string())
    }
}
