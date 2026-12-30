//! Deterministic conservative nesting. Free rectangles account for the gap
//! once. Keep the real face-A geometry for display and vector exchange.
use super::{EPS, Job, Part};
use benchup_core::{
    DVec2,
    cnc_plan::{Placement, Plan, Sheet},
    tr,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bounds {
    pub min: DVec2,
    pub max: DVec2,
}
impl Bounds {
    fn usable(sheet: &Sheet, margin: f64, gap: f64) -> Self {
        Self {
            min: DVec2::splat(margin),
            max: DVec2::new(sheet.width, sheet.height) + DVec2::splat(gap - margin),
        }
    }
    pub fn of(p: &Part, at: Placement) -> Self {
        let min = DVec2::new(at.x, at.y);
        Self {
            min,
            max: min + at.size(p.size.truncate()),
        }
    }
    fn contains(self, other: Self) -> bool {
        (other.min - self.min).min_element() >= -EPS && (self.max - other.max).min_element() >= -EPS
    }
    fn intersects(self, other: Self, gap: f64) -> bool {
        (self.max - other.min).min_element() + gap > EPS
            && (other.max - self.min).min_element() + gap > EPS
    }
}

impl Part {
    pub fn blank(&self) -> Sheet {
        let [l, w, _] = self.stock_lwt.unwrap_or([2440., 1220., self.size.z]);
        // A narrow board is still a valid blank. Inventing a full sheet here
        // overstates the available area and can hide a part that cannot fit.
        let (width, height) = if w > EPS && l > EPS {
            (w, l)
        } else {
            (1220., 2440.)
        };
        Sheet {
            width,
            height,
            thickness: if self.size.z > EPS { self.size.z } else { 18. },
            material: self.material.clone(),
            material_id: self.material_id,
        }
    }
    fn matches_sheet(&self, s: &Sheet) -> bool {
        self.material == s.material
            && self.material_id == s.material_id
            && (self.size.z - s.thickness).abs() <= 0.05
    }
    pub fn fits_grain(&self, turns: u8) -> bool {
        let axis = self.grain_local.unwrap_or(benchup_core::DVec3::X);
        (if turns % 2 == 0 { axis.y } else { axis.x }).abs() > 1. - 1e-6
    }
    pub fn placement(&self) -> Placement {
        Placement {
            grain: self.grain_local.is_some(),
            turns: u8::from(self.size.x > self.size.y),
            ..Default::default()
        }
    }
}

pub(crate) fn included<'a>(job: &'a Job, plan: &'a Plan) -> impl Iterator<Item = &'a Part> {
    job.parts.iter().filter(|p| !plan.excluded.contains(&p.id))
}

pub(crate) fn fits_machine(sheet: &Sheet, machine: [f64; 2]) -> bool {
    sheet.width > 0.
        && sheet.height > 0.
        && sheet.thickness > 0.
        && sheet.width <= machine[0] + EPS
        && sheet.height <= machine[1] + EPS
}

pub(crate) type Issues = BTreeMap<String, Vec<String>>;
pub(crate) fn inspect(job: &Job, plan: &Plan, machine: [f64; 2]) -> Issues {
    let mut errors = Issues::new();
    let mut sheets = vec![Vec::<(&Part, Bounds)>::new(); plan.sheets.len()];
    for p in included(job, plan) {
        let mut reasons = p.warnings.clone();
        if !p.ready() && reasons.is_empty() {
            reasons.push(tr!("cnc.pending").into());
        }
        let at = plan.placements.get(&p.id).copied().unwrap_or_default();
        if let Some((i, f)) = at.sheet.and_then(|i| plan.sheets.get(i).map(|f| (i, f))) {
            if !fits_machine(f, machine) {
                reasons.push(tr!("cnc.capacity").into());
            }
            if !p.matches_sheet(f) {
                reasons.push(tr!("cnc.incompatible").into())
            }
            if at.grain && !p.fits_grain(at.turns) {
                reasons.push(tr!("cnc.grain_conflict").into());
            }
            let bounds = Bounds::of(p, at);
            if !Bounds::usable(f, plan.margin, 0.).contains(bounds) || p.size.min_element() <= EPS {
                reasons.push(tr!("cnc.outside").into());
            }
            for &(q, prev) in &sheets[i] {
                if bounds.intersects(prev, plan.gap) {
                    let msg = if bounds.intersects(prev, 0.) {
                        tr!("cnc.overlap")
                    } else {
                        tr!("cnc.spacing")
                    };
                    reasons.push(format!("{msg} · {}", q.id));
                    errors
                        .entry(q.id.clone())
                        .or_default()
                        .push(format!("{msg} · {}", p.id));
                }
            }
            sheets[i].push((p, bounds));
        } else {
            reasons.push(tr!("cnc.unplaced").into());
        }
        if !reasons.is_empty() {
            errors.insert(p.id.clone(), reasons);
        }
    }
    errors
}

struct Free(Vec<Bounds>);
impl Free {
    fn new(sheet: &Sheet, plan: &Plan) -> Self {
        Self(vec![Bounds::usable(sheet, plan.margin, plan.gap)])
    }
    fn reserve(&mut self, p: &Part, at: Placement, gap: f64) {
        let b = Bounds::of(p, at);
        let cut = Bounds {
            min: b.min,
            max: b.max + DVec2::splat(gap),
        };
        let mut next = vec![];
        for f in self.0.drain(..) {
            if !f.intersects(cut, 0.) {
                next.push(f);
                continue;
            }
            for axis in 0..2 {
                if f.min[axis] + EPS < cut.min[axis] {
                    let mut a = f;
                    a.max[axis] = cut.min[axis];
                    next.push(a);
                }
                if cut.max[axis] + EPS < f.max[axis] {
                    let mut a = f;
                    a.min[axis] = cut.max[axis];
                    next.push(a);
                }
            }
        }
        for f in next {
            if !self.0.iter().any(|r| r.contains(f)) {
                self.0.retain(|r| !f.contains(*r));
                self.0.push(f);
            }
        }
    }
    fn place(&self, p: &Part, old: Placement, gap: f64) -> Option<Placement> {
        let mut best = None;
        let mut score = f64::INFINITY;
        for r in &self.0 {
            for turns in [old.turns, (old.turns.wrapping_add(1)) % 4] {
                if old.grain && !p.fits_grain(turns) {
                    continue;
                }
                let at = Placement {
                    x: r.min.x,
                    y: r.min.y,
                    turns,
                    ..old
                };
                let rem = r.max - r.min - at.size(p.size.truncate()) - DVec2::splat(gap);
                if rem.min_element() >= -EPS && rem.min_element() < score {
                    score = rem.min_element();
                    best = Some(at);
                }
            }
        }
        best
    }
}

/// Keep locked placements and optionally all existing ones. Never silently
/// replace a custom stock size when adding another sheet of the same material.
pub(crate) fn arrange(
    job: &Job,
    plan: &mut Plan,
    machine: [f64; 2],
    add: bool,
    only_unplaced: bool,
    template: usize,
) {
    let mut free: Vec<_> = plan.sheets.iter().map(|f| Free::new(f, plan)).collect();
    let mut todo = vec![];
    for p in &job.parts {
        let at = plan
            .placements
            .entry(p.id.clone())
            .or_insert_with(|| p.placement());
        if plan.excluded.contains(&p.id) {
            continue;
        }
        if let Some(i) = at
            .sheet
            .filter(|&i| i < free.len() && (at.locked || only_unplaced))
        {
            free[i].reserve(p, *at, plan.gap);
        } else {
            at.sheet = None;
            at.locked = false;
            if p.size.min_element() > EPS {
                todo.push(p);
            }
        }
    }
    todo.sort_by(|a, b| (b.size.x * b.size.y).total_cmp(&(a.size.x * a.size.y)));
    for p in todo {
        let old = plan.placements[&p.id];
        let find = |i: usize, f: &Sheet| {
            if !p.matches_sheet(f) || !fits_machine(f, machine) {
                return None;
            }
            free[i].place(p, old, plan.gap).map(|a| (i, a))
        };
        let mut next = plan.sheets.iter().enumerate().find_map(|(i, f)| find(i, f));
        if next.is_none() && add {
            let f = plan
                .sheets
                .get(template)
                .filter(|f| p.matches_sheet(f))
                .or_else(|| plan.sheets.iter().find(|f| p.matches_sheet(f)))
                .cloned()
                .unwrap_or_else(|| p.blank());
            let available = Free::new(&f, plan);
            if p.matches_sheet(&f)
                && fits_machine(&f, machine)
                && let Some(at) = available.place(p, old, plan.gap)
            {
                next = Some((free.len(), at));
                free.push(available);
                plan.sheets.push(f);
            }
        }
        if let Some((i, mut at)) = next {
            at.sheet = Some(i);
            free[i].reserve(p, at, plan.gap);
            plan.placements.insert(p.id.clone(), at);
        }
    }
}

pub(crate) fn prepare(job: &Job, saved: Option<&Plan>, machine: [f64; 2]) -> Plan {
    let mut plan = saved.cloned().unwrap_or_default();
    plan.margin = plan.margin.max(0.);
    plan.gap = plan.gap.max(0.);
    if saved.is_none()
        && let Some(p) = job.parts.first()
    {
        plan.sheets.push(p.blank());
    }
    for p in &job.parts {
        let at = plan
            .placements
            .entry(p.id.clone())
            .or_insert_with(|| p.placement());
        at.turns %= 4;
        if at.sheet.is_none_or(|i| i >= plan.sheets.len()) {
            at.sheet = None;
            at.locked = false;
        }
    }
    if saved.is_none() {
        arrange(job, &mut plan, machine, true, false, 0);
    }
    plan
}

/// Trim only unused stock at +X and +Y. The origin and all part positions
/// (including locked parts) remain unchanged. Never silently enlarge a blank.
pub(crate) fn trimmed_size(job: &Job, plan: &Plan, i: usize) -> Option<DVec2> {
    let sheet = plan.sheets.get(i)?;
    let size = DVec2::new(sheet.width, sheet.height);
    let mut max = DVec2::ZERO;
    for p in included(job, plan) {
        let a = plan.placements[&p.id];
        if a.sheet != Some(i) {
            continue;
        }
        let b = Bounds::of(p, a);
        if !Bounds::usable(sheet, plan.margin, 0.).contains(b) {
            return None;
        }
        max = max.max(b.max);
    }
    if max == DVec2::ZERO {
        return None;
    }
    let trimmed = ((max + DVec2::splat(plan.margin - EPS)).ceil()).min(size);
    (trimmed != size).then_some(trimmed)
}

pub(crate) fn remove_sheet(plan: &mut Plan, index: usize) {
    plan.sheets.remove(index);
    for a in plan.placements.values_mut() {
        if let Some(i) = a.sheet {
            if i == index {
                a.sheet = None;
                a.locked = false;
            } else if i > index {
                a.sheet = Some(i - 1);
            }
        }
    }
}

/// Move a group as one transaction. If a part cannot fit, leave the plan intact.
pub(crate) fn transfer(
    plan: &mut Plan,
    job: &Job,
    ids: &std::collections::BTreeSet<String>,
    dest: Option<usize>,
) -> bool {
    let mut result = plan.placements.clone();
    let mut free = dest.map(|i| Free::new(&plan.sheets[i], plan));
    for p in included(job, plan) {
        let a = result[&p.id];
        if a.sheet == dest
            && let Some(f) = free.as_mut()
        {
            f.reserve(p, a, plan.gap);
        }
    }
    for p in included(job, plan).filter(|p| ids.contains(&p.id)) {
        let mut a = result[&p.id];
        if a.sheet == dest {
            continue;
        }
        if a.locked {
            return false;
        }
        if let Some(i) = dest {
            if !p.matches_sheet(&plan.sheets[i]) {
                return false;
            }
            let f = free.as_mut().unwrap();
            let Some(at) = f.place(p, a, plan.gap) else {
                return false;
            };
            a = at;
            f.reserve(p, a, plan.gap);
        }
        a.sheet = dest;
        result.insert(p.id.clone(), a);
    }
    plan.placements = result;
    true
}

/// Inactive parts retain their layout when the user changes the batch.
pub(crate) fn empty_sheets(plan: &Plan) -> Vec<usize> {
    let mut used = vec![false; plan.sheets.len()];
    for a in plan.placements.values() {
        if let Some(state) = a.sheet.and_then(|i| used.get_mut(i)) {
            *state = true;
        }
    }
    used.into_iter()
        .enumerate()
        .filter_map(|(i, used)| (!used).then_some(i))
        .collect()
}
