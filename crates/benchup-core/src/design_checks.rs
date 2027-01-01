//! Workshop checks against source boards and evaluated cuts. The UI caches
//! each scan by document revision. Only decisions travel with the project.
use crate::{
    Axis, DVec3, MaterialId, Model, ObjectKind, StockMaterial,
    connections::{Connection, ConnectionOperation::Joinery},
    inference::AxisConstraint,
    joinery::{JointKind, JointSettings},
    part_box::blank,
    part_contact::shared_wood,
    router::Profile,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Collision,
    Roundover,
    Cut,
    Overlap,
    Thin,
    Missing,
    Grain,
    Assembly,
}
use Kind::*;
impl Kind {
    pub fn manual(self) -> bool {
        matches!(self, Grain | Assembly)
    }
    pub fn severity(self) -> usize {
        match self {
            Collision | Roundover | Cut => 0,
            Overlap | Thin => 1,
            Missing => 2,
            Grain | Assembly => 3,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub kind: Kind,
    pub parts: Vec<u64>,
    pub resolved: bool,
    pub measure: f64,
    #[serde(default)]
    pub size: f64,
    #[serde(default)]
    pub applied: Option<Fix>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fix {
    Mitre([bool; 2]),
    Shorten([f64; 2]),
    Radius(f64),
    RemoveProfile,
    Trim {
        axis: usize,
        pivot: DVec3,
        factor: f64,
    },
    Join(JointSettings),
    Stock(MaterialId),
}
#[derive(Clone, Debug)]
pub struct Finding {
    pub key: String,
    pub kind: Kind,
    pub parts: Vec<u64>,
    pub sources: Vec<u64>,
    pub anchor: DVec3,
    pub measure: f64,
    pub size: f64,
    pub detail: String,
    pub fixes: Vec<Fix>,
    pub resolved: bool,
    pub deferred: bool,
}
impl Finding {
    fn new(
        kind: Kind,
        parts: Vec<u64>,
        sources: Vec<u64>,
        anchor: DVec3,
        measure: f64,
        size: f64,
    ) -> Self {
        let key = format!(
            "{kind:?}/{:?}",
            if sources.is_empty() { &parts } else { &sources }
        );
        Self {
            key,
            kind,
            parts,
            sources,
            anchor,
            measure,
            size,
            detail: String::new(),
            fixes: vec![],
            resolved: false,
            deferred: false,
        }
    }
    pub fn pending(&self) -> bool {
        !self.resolved && !self.deferred && !self.kind.manual()
    }
    pub fn record(&self, model: &mut Model, resolved: bool) {
        model.design_reviews.insert(
            self.key.clone(),
            Review {
                kind: self.kind,
                parts: self.parts.clone(),
                resolved,
                measure: self.measure,
                size: self.size,
                applied: None,
            },
        );
    }
    /// Build the exact model shown in Preview. A failed change never mutates
    /// the source document. Applying a preview is one ordinary history entry.
    pub fn preview(
        &self,
        model: &Model,
        choice: usize,
        catalog: &BTreeMap<MaterialId, StockMaterial>,
    ) -> Result<Model, String> {
        let error = || tr!("checks.unavailable").to_string();
        let mut m = model.clone();
        let fix = self.fixes.get(choice).ok_or_else(error)?;
        let id = self.parts[0];
        if m.selection_protected(&self.parts.iter().copied().collect())
            || self
                .parts
                .iter()
                .any(|&id| m.is_locked(id) || m.is_hidden(id))
        {
            return Err(error());
        }
        match fix {
            Fix::Mitre(_) | Fix::Shorten(_) => {
                for (i, key) in self.sources.iter().enumerate() {
                    let Joinery(s) = &mut m.connections.get_mut(key).ok_or_else(error)?.operation
                    else {
                        return Err(error());
                    };
                    match fix {
                        Fix::Mitre(reverse) => {
                            s.mitred = true;
                            s.reverse_mitre = reverse[i]
                        }
                        Fix::Shorten(length) => {
                            s.tenon_length = Some(length[i]);
                            s.mitred = false;
                            s.reverse_mitre = false
                        }
                        _ => unreachable!(),
                    }
                }
            }
            Fix::Radius(radius) => {
                m.routes.get_mut(&self.sources[0]).ok_or_else(error)?.width = *radius
            }
            Fix::RemoveProfile => {
                m.routes.remove(&self.sources[0]);
            }
            Fix::Trim {
                axis,
                pivot,
                factor,
            } => {
                m.scale_selection_constrained(
                    &BTreeSet::from([id]),
                    *pivot,
                    *factor,
                    Some(AxisConstraint::Axis([Axis::X, Axis::Y, Axis::Z][*axis])),
                )?;
            }
            Fix::Join(settings) => {
                m.add_connection(Connection {
                    members: [id, self.parts[1]],
                    entry_face: None,
                    operation: Joinery(settings.clone()),
                })?;
            }
            Fix::Stock(stock) => {
                m.stock_materials
                    .insert(*stock, catalog.get(stock).ok_or_else(error)?.clone());
                let object = m.objects.get_mut(&id).ok_or_else(error)?;
                object.stock_material_id = Some(*stock);
                object.stock_material = None;
            }
        }
        m.resolve_relations(model)?;
        m.validate_constraints()?;
        m.validate()?;
        if !matches!(fix, Fix::Stock(_)) {
            let after = m.evaluate_joinery();
            if !after.errors.is_empty() {
                let existing = model.evaluate_joinery().errors;
                if after.errors.iter().any(|(key, _)| {
                    self.sources.contains(key) || !existing.iter().any(|(old, _)| old == key)
                }) {
                    return Err(error());
                }
            }
            if self.kind == Collision
                && after
                    .model
                    .joint_interference(&m, self.parts[0], self.parts[1], self.parts[2])?
                    .is_some()
            {
                return Err(error());
            }
        }
        self.record(&mut m, true);
        if let Some(review) = m.design_reviews.get_mut(&self.key) {
            review.applied = Some(fix.clone());
        }
        m.design_reviews.retain(|_, r| !r.kind.manual());
        Ok(m)
    }
}

#[derive(Clone, Debug)]
pub struct Board {
    pub lo: DVec3,
    pub hi: DVec3,
    pub dimensions: [f64; 3],
    pub aligned: bool,
}
impl Board {
    fn center(&self) -> DVec3 {
        (self.lo + self.hi) * 0.5
    }
}
#[derive(Default)]
pub struct Report {
    pub boards: BTreeMap<u64, Board>,
    pub joints: usize,
    pub profiles: usize,
    pub findings: Vec<Finding>,
    pub partial: bool,
}
fn stock(m: &Model, mut id: u64) -> Option<&StockMaterial> {
    loop {
        if let Some(s) = m.object_stock_material(m.objects.get(&id)?) {
            return Some(s);
        }
        id = m.parent(id)?;
    }
}
fn detect_overlap(
    m: &Model,
    boards: &BTreeMap<u64, Board>,
    a: u64,
    b: u64,
    lo: DVec3,
    hi: DVec3,
) -> Finding {
    let size = hi - lo;
    // Only trim a rectangular, unlinked blank from an end. A through
    // intersection, rotated stock or shaped part needs a human decision.
    for (id, target) in [(a, b), (b, a)] {
        let part = &boards[&id];
        let other = &boards[&target];
        if !part.aligned || !other.aligned {
            continue;
        }
        let dims = part.hi - part.lo;
        let d = (0..3).max_by(|&x, &y| dims[x].total_cmp(&dims[y])).unwrap();
        if size[d] >= dims[d] - 1e-6 || (0..3).any(|i| i != d && size[i] < dims[i] - 1e-6) {
            continue;
        }
        let pivot = if (lo[d] - part.lo[d]).abs() < 1e-6 {
            part.hi
        } else if (hi[d] - part.hi[d]).abs() < 1e-6 {
            part.lo
        } else {
            continue;
        };
        let mut f = Finding::new(
            Overlap,
            vec![id, target],
            vec![],
            (lo + hi) * 0.5,
            size[d],
            dims[d],
        );
        let object = &m.objects[&id];
        if !matches!(object.kind, ObjectKind::Component { .. })
            && object
                .entities
                .iter()
                .filter(|k| m.faces.contains_key(k))
                .count()
                == 6
            && !object.entities.iter().any(|k| m.routes.contains_key(k))
            && m.entity_in_context(id) == Some(id)
        {
            f.fixes.push(Fix::Trim {
                axis: d,
                pivot,
                factor: 1. - size[d] / dims[d],
            });
        }
        let w = (0..3)
            .filter(|&i| i != d)
            .min_by(|&i, &j| dims[i].total_cmp(&dims[j]))
            .unwrap();
        let s = JointSettings {
            depth_axis: d,
            width_axis: w,
            ..Default::default()
        };
        if m.supported_joinery_axes([id, target], &s).contains(&(d, w))
            && m.entity_in_context(target) == Some(target)
            && m.entity_in_context(id) == Some(id)
        {
            f.fixes.push(Fix::Join(s));
        }
        return f;
    }
    Finding::new(
        Overlap,
        vec![a, b],
        vec![],
        (lo + hi) * 0.5,
        size.min_element(),
        0.,
    )
}
pub fn scan(m: &Model, catalog: &BTreeMap<MaterialId, StockMaterial>) -> Report {
    scan_with_evaluation(m, catalog, None)
}

/// Reuse a complete evaluation of this exact model, never a scoped edit or preview.
pub fn scan_with_evaluation(
    m: &Model,
    catalog: &BTreeMap<MaterialId, StockMaterial>,
    cached: Option<&crate::joinery::GeometryEvaluation>,
) -> Report {
    let mut r = Report::default();
    let mut popular = BTreeMap::new();
    for (&id, object) in &m.objects {
        if !m.is_board_object(id) || m.is_hidden(id) {
            continue;
        }
        let Some((lo, hi)) = m.selection_bounds(&BTreeSet::from([id])) else {
            continue;
        };
        let frame = m.joinery_frame(id).ok();
        let mut dims = blank(m, id).unwrap_or((hi - lo).to_array());
        dims.sort_by(f64::total_cmp);
        r.boards.insert(
            id,
            Board {
                lo,
                hi,
                dimensions: dims,
                aligned: frame.is_some_and(|fr| fr.is_project_aligned()),
            },
        );
        if let Some(key) = object.stock_material_id {
            *popular.entry(key).or_insert(0i32) += 1;
        }
    }
    let mut joined = BTreeSet::new();
    let mut receivers: BTreeMap<u64, Vec<(u64, u64, &JointSettings)>> = BTreeMap::new();
    for (&key, c) in &m.connections {
        let [a, b] = c.members;
        if !r.boards.contains_key(&a) || !r.boards.contains_key(&b) {
            continue;
        }
        joined.insert((a.min(b), a.max(b)));
        if let Joinery(s) = &c.operation {
            r.joints += 1;
            if s.kind == JointKind::MortiseTenon {
                receivers.entry(b).or_default().push((key, a, s));
            }
        }
    }
    let needs_geometry = r.joints > 0 || !m.routes.is_empty();
    let fresh = (needs_geometry && cached.is_none()).then(|| m.evaluate_joinery());
    let evaluated = cached.filter(|_| needs_geometry).or(fresh.as_ref());
    let mut common = BTreeSet::new();
    for (&receiver, entries) in &receivers {
        for (i, &(key, a, s)) in entries.iter().enumerate() {
            for &(key2, b, t) in &entries[i + 1..] {
                let (aa, bb) = (&r.boards[&a], &r.boards[&b]);
                let lo = aa.lo.max(bb.lo);
                let hi = aa.hi.min(bb.hi);
                if (hi - lo).min_element() < 1e-6 {
                    continue;
                }
                let rec = &r.boards[&receiver];
                if lo.cmpge(rec.lo - DVec3::splat(1e-6)).all()
                    && hi.cmple(rec.hi + DVec3::splat(1e-6)).all()
                {
                    common.insert((a.min(b), a.max(b)));
                }
                let defect = match evaluated
                    .unwrap()
                    .model
                    .joint_interference(m, a, b, receiver)
                {
                    Ok(Some(d)) => d,
                    Ok(None) => continue,
                    Err(_) => {
                        r.partial = true;
                        continue;
                    }
                };
                let (l, h) = defect
                    .triangles
                    .iter()
                    .flatten()
                    .fold((DVec3::MAX, DVec3::MIN), |(l, h), &p| (l.min(p), h.max(p)));
                let amount = (h - l).min_element();
                let mut f = Finding::new(
                    Collision,
                    vec![a, b, receiver],
                    vec![key, key2],
                    defect.anchor,
                    amount,
                    0.,
                );
                if let (Ok(x), Ok(y)) = (
                    m.prepare_joinery([a, receiver]),
                    m.prepare_joinery([b, receiver]),
                ) {
                    let lengths = [(x, s), (y, t)].map(|(options, settings)| {
                        let (l, h) = options.overlap().bounds;
                        settings
                            .tenon_length
                            .unwrap_or((h - l)[settings.depth_axis])
                    });
                    f.size = lengths[0];
                    if aa.aligned
                        && bb.aligned
                        && s.depth_axis == t.width_axis
                        && t.depth_axis == s.width_axis
                    {
                        // The corner facing the adjacent shoulder is bevelled.
                        f.fixes.push(Fix::Mitre([
                            y.forward(t.depth_axis),
                            x.forward(s.depth_axis),
                        ]));
                    }
                    let shorter = lengths.map(|v| v - amount - 0.002);
                    if shorter.iter().all(|v| *v > 0.001) {
                        f.fixes.push(Fix::Shorten(shorter));
                    }
                }
                r.findings.push(f);
            }
        }
    }
    let mut bad_routes = BTreeSet::new();
    for (&edge, s) in &m.routes {
        let Some(id) = m.route_board(edge) else {
            continue;
        };
        let Some(board) = r.boards.get(&id) else {
            continue;
        };
        r.profiles += 1;
        if s.profile != Profile::Roundover {
            continue;
        }
        let (a, b) = m.points(&m.edges[&edge]);
        let Some(frame) = m.joinery_frame(id).ok() else {
            continue;
        };
        let Some((l, h)) = frame.bounds(m, id) else {
            continue;
        };
        let dir = (frame.local(a) - frame.local(b)).normalize_or_zero().abs();
        let available = (0..3)
            .filter(|&d| dir[d] < 1e-6)
            .map(|i| (h - l)[i])
            .reduce(f64::min)
            .unwrap_or(board.dimensions[0]);
        if s.width > available + 1e-6 {
            let mut f = Finding::new(
                Roundover,
                vec![id],
                vec![edge],
                (a + b) * 0.5,
                s.width,
                available,
            );
            if available >= 0.0003 {
                f.fixes.push(Fix::Radius((available / 3.).min(0.006)))
            }
            f.fixes.push(Fix::RemoveProfile);
            bad_routes.insert(edge);
            r.findings.push(f);
        }
    }
    if let Some(eval) = evaluated {
        for &(key, ref msg) in &eval.errors {
            if bad_routes.contains(&key) {
                continue;
            }
            let parts = if let Some(c) = m.connections.get(&key) {
                c.members.to_vec()
            } else if let Some(id) = m.route_board(key) {
                vec![id]
            } else {
                continue;
            };
            if !parts.iter().all(|id| r.boards.contains_key(id)) {
                continue;
            }
            let mut f = Finding::new(
                Cut,
                parts.clone(),
                vec![key],
                r.boards[&parts[0]].center(),
                0.,
                0.,
            );
            f.detail = msg.clone();
            r.findings.push(f);
        }
    }
    // Sweep along X, then test both other axes. Bound the work for large,
    // densely overlapping imports and make incomplete coverage explicit.
    let mut ids: Vec<_> = r.boards.keys().copied().collect();
    ids.sort_by(|a, b| r.boards[a].lo.x.total_cmp(&r.boards[b].lo.x));
    let mut pairs = 0;
    let mut near = Vec::new();
    'sweep: for (i, &a) in ids.iter().enumerate() {
        let aa = &r.boards[&a];
        for &b in &ids[i + 1..] {
            let bb = &r.boards[&b];
            if bb.lo.x >= aa.hi.x - 1e-5 {
                break;
            }
            pairs += 1;
            if pairs > 200_000 {
                r.partial = true;
                break 'sweep;
            }
            let pair = (a.min(b), a.max(b));
            if joined.contains(&pair) || common.contains(&pair) {
                continue;
            }
            let lo = aa.lo.max(bb.lo);
            let hi = aa.hi.min(bb.hi);
            if (hi - lo).min_element() > 1e-5 {
                near.push([a, b]);
            }
        }
    }
    let cut = |id: u64| evaluated.map(|e| &e.model).filter(|e| e.objects.contains_key(&id)).unwrap_or(m);
    let shared = shared_wood(cut, &near);
    for (&[a, b], shared) in near.iter().zip(shared) {
        let (lo, hi) = match shared {
            Ok(None) => continue,
            Ok(Some(region)) => (region.lo, region.hi),
            // Loose faces enclose no wood; say that this pair was not checked.
            Err(_) => {
                r.partial = true;
                continue;
            }
        };
        if r.findings.len() >= 1000 {
            r.partial = true;
            break;
        }
        r.findings.push(detect_overlap(m, &r.boards, a, b, lo, hi));
    }
    for (&id, board) in &r.boards {
        let current = stock(m, id);
        let [thick, width, len] = board.dimensions;
        if current.is_some_and(|s| s.dimensions[0] as f64 >= thick * 10000. - 0.01) {
            continue;
        }
        let mut f = Finding::new(
            if current.is_some() { Thin } else { Missing },
            vec![id],
            vec![],
            board.center(),
            current.map_or(0., |s| s.dimensions[0] as f64 / 10000.),
            thick,
        );
        let mut choices: Vec<_> = catalog
            .iter()
            .filter(|(_, s)| {
                let d = s.dimensions;
                (d[0] as f64) >= thick * 10000. - 0.01
                    && (d[1] == 0 || d[1] as f64 >= width * 10000. - 0.01)
                    && (d[2] == 0 || d[2] as f64 >= len * 10000. - 0.01)
            })
            .collect();
        choices.sort_by_key(|&(key, s)| {
            (
                current.is_some_and(|c| c.name != s.name),
                !m.stock_materials.contains_key(key),
                -popular.get(key).copied().unwrap_or_default(),
                s.dimensions,
            )
        });
        f.fixes = choices
            .into_iter()
            .take(2)
            .map(|(&id, _)| Fix::Stock(id))
            .collect();
        r.findings.push(f)
    }
    if let Some((&id, board)) = r
        .boards
        .iter()
        .max_by(|a, b| a.1.dimensions[1].total_cmp(&b.1.dimensions[1]))
    {
        r.findings.push(Finding::new(
            Grain,
            vec![id],
            vec![],
            board.center(),
            board.dimensions[1],
            0.,
        ));
        r.findings.push(Finding::new(
            Assembly,
            vec![],
            vec![],
            board.center(),
            0.,
            0.,
        ));
    }
    for f in &mut r.findings {
        if f.parts.iter().any(|&id| m.is_locked(id)) {
            f.fixes.clear()
        }
        if let Some(review) = m.design_reviews.get(&f.key).filter(|v| {
            v.parts == f.parts && v.kind == f.kind && (v.measure - f.measure).abs() < 1e-7
        }) {
            f.resolved = f.kind.manual() && review.resolved;
            f.deferred = !review.resolved && f.kind.severity() != 0;
        }
    }
    let live: BTreeSet<_> = r.findings.iter().map(|f| f.key.clone()).collect();
    for (key, v) in &m.design_reviews {
        if !v.resolved
            || v.kind.manual()
            || live.contains(key)
            || v.parts.is_empty()
            || !v.parts.iter().all(|id| r.boards.contains_key(id))
        {
            continue;
        }
        let mut f = Finding::new(
            v.kind,
            v.parts.clone(),
            vec![],
            r.boards[&v.parts[0]].center(),
            v.measure,
            v.size,
        );
        if let Some(fix) = &v.applied
            && !matches!(fix,Fix::Stock(id) if !catalog.contains_key(id))
        {
            f.fixes.push(fix.clone())
        }
        f.key = key.clone();
        f.resolved = true;
        r.findings.push(f);
    }
    r.findings.sort_by_key(|f| f.kind);
    r
}

/// An editable example made with the same board and joint primitives as Design.
pub fn hall_bench() -> Result<Model, String> {
    fn board(
        m: &mut Model,
        name: &str,
        start: [i32; 3],
        end: [i32; 3],
        material: Option<MaterialId>,
    ) -> Result<u64, String> {
        let lo = DVec3::from_array(start.map(|v| v as f64 / 1000.));
        let hi = DVec3::from_array(end.map(|v| v as f64 / 1000.));
        let mut body = Model::default();
        let p = [
            lo,
            DVec3::new(hi.x, lo.y, lo.z),
            DVec3::new(hi.x, hi.y, lo.z),
            DVec3::new(lo.x, hi.y, lo.z),
        ];
        for i in 0..4 {
            body.add_edge(p[i], p[(i + 1) % 4])?;
        }
        let face = *body.faces.keys().next().unwrap();
        let normal = crate::faces::plane(&body, &body.faces[&face].vertices)
            .unwrap()
            .normal;
        body.push_pull(face, (hi.z - lo.z) / normal.z)?;
        let ids = m.paste_entities(&body, DVec3::ZERO);
        let id = m
            .make_object(&ids, false, name)
            .ok_or(tr!("checks.unavailable"))?;
        m.objects.get_mut(&id).unwrap().stock_material_id = material;
        let extent = hi - lo;
        let grain = if extent.z > extent.x.max(extent.y) {
            DVec3::Z
        } else if extent.y > extent.x {
            DVec3::Y
        } else {
            DVec3::X
        };
        m.set_grain_direction(id, Some(grain))?;
        Ok(id)
    }
    let mut m = Model::default();
    let mut material = |name: &str, t| {
        let id = MaterialId::new_v4();
        m.stock_materials.insert(
            id,
            StockMaterial {
                name: name.to_owned(),
                dimensions: [t, 4000, 20000],
                species: None,
            },
        );
        Some(id)
    };
    let oak = material(tr!("stock_settings.white_oak"), 450);
    let walnut = material(tr!("stock_settings.black_walnut"), 220);
    for t in [270, 320, 450] {
        material(tr!("stock_settings.black_walnut"), t);
    }
    let fl = board(&mut m, tr!("checks.fl"), [20, 20, 0], [65, 65, 425], oak)?;
    let fr = board(&mut m, tr!("checks.fr"), [835, 20, 0], [880, 65, 425], oak)?;
    let bl = board(&mut m, tr!("checks.bl"), [20, 285, 0], [65, 330, 425], None)?;
    let br = board(
        &mut m,
        tr!("checks.br"),
        [835, 285, 0],
        [880, 330, 425],
        oak,
    )?;
    let front = board(
        &mut m,
        tr!("checks.front"),
        [53, 31, 340],
        [863, 51, 425],
        oak,
    )?;
    let right = board(
        &mut m,
        tr!("checks.right"),
        [849, 37, 340],
        [869, 297, 425],
        oak,
    )?;
    let back = board(
        &mut m,
        tr!("checks.back"),
        [53, 299, 340],
        [847, 319, 425],
        oak,
    )?;
    let left = board(
        &mut m,
        tr!("checks.left"),
        [31, 53, 340],
        [51, 297, 425],
        oak,
    )?;
    let rail = board(
        &mut m,
        tr!("checks.rail"),
        [53, 31, 78],
        [847, 51, 120],
        oak,
    )?;
    let rear = board(
        &mut m,
        tr!("checks.rear"),
        [53, 299, 78],
        [847, 319, 120],
        oak,
    )?;
    let shelf = board(
        &mut m,
        tr!("checks.shelf"),
        [65, 25, 120],
        [835, 325, 138],
        oak,
    )?;
    let top = board(
        &mut m,
        tr!("checks.top"),
        [0, 0, 425],
        [900, 350, 450],
        walnut,
    )?;
    for (a, b, d) in [
        (front, fr, 0),
        (right, fr, 1),
        (front, fl, 0),
        (right, br, 1),
        (back, br, 0),
        (back, bl, 0),
        (left, bl, 1),
        (left, fl, 1),
        (rail, fr, 0),
        (rear, br, 0),
        (rear, bl, 0),
    ] {
        m.add_connection(Connection {
            members: [a, b],
            entry_face: None,
            operation: Joinery(JointSettings {
                depth_axis: d,
                width_axis: 1 - d,
                width_ratio: 0.4,
                ..Default::default()
            }),
        })?;
    }
    for (a, b) in [(fl, top), (fr, top), (bl, top), (br, top), (rear, shelf)] {
        m.add_connection(Connection {
            members: [a, b],
            entry_face: None,
            operation: Joinery(JointSettings {
                kind: JointKind::Dowel,
                depth_axis: 2,
                width_axis: 0,
                pocket_depth: 0.008,
                pocket_thickness: 0.006,
                ..Default::default()
            }),
        })?;
    }
    let edge = m.objects[&shelf]
        .entities
        .iter()
        .filter_map(|k| m.edges.get(k))
        .find(|edge| {
            let (a, b) = m.points(edge);
            (a.x - b.x).abs() > 0.7 && (a.y - 0.025).abs() < 1e-6 && (a.z - 0.138).abs() < 1e-6
        })
        .unwrap();
    m.routes.insert(
        edge.id,
        crate::router::Settings {
            profile: Profile::Roundover,
            width: 0.022,
            ..Default::default()
        },
    );
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// An L-shaped part and a bar lying in its corner, `deep` into the wood.
    fn corner_and_bar(deep: f64) -> Model {
        let mut m = Model::default();
        for (name, outline, height) in [
            ("Corner", vec![[0., 0.], [0.4, 0.], [0.4, 0.1], [0.1, 0.1], [0.1, 0.4], [0., 0.4]], 0.1),
            ("Bar", vec![[0.1 - deep, 0.1], [0.4, 0.1], [0.4, 0.2], [0.1 - deep, 0.2]], 0.1),
        ] {
            let mut body = Model::default();
            let p: Vec<DVec3> = outline.iter().map(|q| DVec3::new(q[0], q[1], 0.)).collect();
            for k in 0..p.len() {
                body.add_edge(p[k], p[(k + 1) % p.len()]).unwrap();
            }
            let face = *body.faces.keys().next().unwrap();
            let normal = crate::faces::plane(&body, &body.faces[&face].vertices).unwrap().normal;
            body.push_pull(face, height / normal.z).unwrap();
            let ids = m.paste_entities(&body, DVec3::ZERO);
            m.make_object(&ids, false, name).unwrap();
        }
        m
    }
    #[test]
    fn parts_that_only_touch_inside_each_others_boxes_do_not_overlap() {
        let overlaps = |m: &Model| -> Vec<Finding> {
            scan(m, &BTreeMap::new()).findings.into_iter().filter(|f| f.kind == Overlap).collect()
        };
        assert!(overlaps(&corner_and_bar(0.)).is_empty(), "the bar lies against the corner");
        let found = overlaps(&corner_and_bar(0.02));
        assert_eq!(found.len(), 1);
        assert!((found[0].measure - 0.02).abs() < 1e-6, "the depth of the shared wood: {}", found[0].measure);
    }
    #[test]
    fn loose_faces_are_no_wood_and_a_slanted_part_keeps_its_own_thickness() {
        let mut m = corner_and_bar(0.02);
        let bar = m.objects.iter().find(|(_, o)| o.name == "Bar").map(|(&id, _)| id).unwrap();
        // Without one face the bar encloses nothing.
        let mut open = m.clone();
        let face = open.objects[&bar].entities.iter().copied().find(|id| open.faces.contains_key(id)).unwrap();
        open.faces.remove(&face);
        open.objects.get_mut(&bar).unwrap().entities.remove(&face);
        let report = scan(&open, &BTreeMap::new());
        assert!(report.partial && report.findings.iter().all(|f| f.kind != Overlap));
        m.rotate_selection(&BTreeSet::from([bar]), DVec3::ZERO, DVec3::Z, 30.).unwrap();
        let sizes = scan(&m, &BTreeMap::new()).boards[&bar].dimensions;
        for (size, expected) in sizes.into_iter().zip([0.1, 0.1, 0.32]) {
            assert!((size - expected).abs() < 1e-6, "{sizes:?}");
        }
    }
    #[test]
    fn hall_bench_measures_real_cuts_and_resolves_every_finding() {
        let mut m = hall_bench().unwrap();
        let report = scan(&m, &m.stock_materials);
        assert_eq!(
            (report.boards.len(), report.joints, report.profiles),
            (12, 16, 1)
        );
        assert_eq!(
            report.findings.iter().map(|f| f.kind).collect::<Vec<_>>(),
            [
                Collision, Roundover, Overlap, Thin, Missing, Grain, Assembly
            ],
            "{:#?}",
            report.findings
        );
        assert!((report.findings[0].measure - 0.008).abs() < 1e-6);
        for issue in report.findings.iter().filter(|f| f.pending()) {
            assert!(issue.fixes.len() >= 2, "{issue:?}");
            for i in 0..2 {
                let candidate = issue
                    .preview(&m, i, &m.stock_materials)
                    .unwrap_or_else(|e| panic!("{issue:?} {i}: {e}"));
                let after = scan(&candidate, &candidate.stock_materials);
                assert!(
                    !after
                        .findings
                        .iter()
                        .any(|f| f.kind == issue.kind && f.pending()),
                    "{i} {issue:?} {:#?}",
                    after.findings
                );
            }
            m = issue.preview(&m, 0, &m.stock_materials).unwrap();
        }
        let after = scan(&m, &m.stock_materials);
        assert_eq!(after.findings.iter().filter(|f| f.resolved).count(), 5);
        assert!(
            !after.partial && !after.findings.iter().any(Finding::pending),
            "{:#?}",
            after.findings
        );
    }
}

#[cfg(test)]
mod history_tests {
    use super::*;
    #[test]
    fn fix_and_decisions_survive_save_and_undo_without_reverting_later_edits() {
        let mut doc = crate::Document {
            model: hall_bench().unwrap(),
            ..Default::default()
        };
        let report = scan(&doc.model, &doc.model.stock_materials);
        let issue = &report.findings[0];
        let before = doc.model.clone();
        let after = issue.preview(&before, 0, &before.stock_materials).unwrap();
        assert_ne!(before.connections, after.connections);
        doc.history
            .record(tr!("checks.apply"), before.clone(), &after);
        doc.model = after.clone();
        assert!(doc.history.can_revert_check(&issue.key));
        report.findings[2].record(&mut doc.model, false);
        report.findings[5].record(&mut doc.model, true);
        doc.history
            .record(tr!("checks.project"), after.clone(), &doc.model);
        let json = serde_json::to_string(&doc).unwrap();
        let mut doc = crate::Document::from_json(&json).unwrap();
        let updated = scan(&doc.model, &doc.model.stock_materials);
        assert!(updated.findings[2].deferred);
        assert!(updated.findings[5].resolved);
        assert!(!doc.history.can_revert_check(&issue.key));
        assert!(doc.history.undo(&mut doc.model));
        assert_eq!(doc.model, after);
        assert!(doc.history.can_revert_check(&issue.key));
        assert!(doc.history.undo(&mut doc.model));
        assert_eq!(doc.model, before);
        assert!(doc.history.redo(&mut doc.model));
        assert_eq!(doc.model, after);
    }
}
