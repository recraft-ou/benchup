//! A row of knekts (Swedish barns: knekt or knäbock): struts from the tie beams
//! up to the rafters, a rail for them to stand against, and short level pieces
//! (tassar) on the wall plate that the rafters stand on. Tass, knekt and rafter
//! close a triangle that takes the rafter's outward push.
use crate::part_box::{PartBox, entity_vertices};
use crate::{DVec2, DVec3, Model, SolidOperation};
use std::collections::BTreeSet;

/// Sizes are width through the frame, then height or depth.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct KnektSettings {
    /// Where the knekt meets the rafter: the share of its length from the wall plate up.
    pub along: f64,
    /// From the middle of the wall plate in to the rail's inner face.
    pub inside: f64,
    pub knekt: [f64; 2],
    pub rail: [f64; 2],
    pub piece: [f64; 2],
    /// How far the tass runs on inside the knekt, and outside the plate.
    pub past: f64,
    pub out: f64,
    /// How deep the tass is notched over the plate, and the rail into the tie beams.
    pub cog: f64,
    pub sink: f64,
    /// How far a knekt between the tie beams hangs below the rail.
    pub hang: f64,
    pub peg: f64,
}

impl Default for KnektSettings {
    fn default() -> Self {
        Self {
            along: 1. / 3., inside: 1.2, knekt: [0.15, 0.15], rail: [0.15, 0.15], piece: [0.15, 0.15],
            past: 0.2, out: 0.08, cog: 0.025, sink: 0.025, hang: 0.06, peg: 0.025,
        }
    }
}

impl KnektSettings {
    pub fn valid(&self) -> bool {
        (0.05..=0.9).contains(&self.along) && (0.1..=10.).contains(&self.inside)
            && [self.knekt, self.rail, self.piece].iter().flatten().all(|s| (0.04..=1.).contains(s))
            && [self.past, self.out, self.cog, self.sink, self.hang].iter().all(|s| (0. ..=1.).contains(s))
            && self.cog <= self.piece[1] * 0.4 && self.sink <= self.rail[1] * 0.5
            && (0.005..=self.piece[1] * 0.4).contains(&self.peg)
    }
}

/// Which part is what, told apart by how they lie.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KnektRoles {
    pub rafters: Vec<u64>,
    pub plates: Vec<u64>,
    pub tie_beams: Vec<u64>,
}

/// What was made, and the new ids of the timbers that were cut.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KnektRow {
    pub knekts: Vec<u64>,
    pub tassar: Vec<u64>,
    pub rails: Vec<u64>,
    pub pegs: Vec<u64>,
    pub rafters: Vec<u64>,
    pub tie_beams: Vec<u64>,
}

impl KnektRow {
    pub fn made(&self) -> impl Iterator<Item = u64> + '_ {
        [&self.knekts, &self.tassar, &self.rails, &self.pegs].into_iter().flatten().copied()
    }
}

/// One side of the roof in section: x outwards from the middle of the wall plate, z up.
#[derive(Clone, Copy)]
struct Section {
    origin: DVec3,
    out: DVec3,
    /// Along the building.
    along: DVec3,
}

impl Section {
    fn flat(&self, p: DVec3) -> DVec3 {
        let p = p - self.origin;
        DVec3::new(p.dot(self.out), p.dot(self.along), p.z)
    }
    /// The board with `ring` in section, from `from` to `to` along the building.
    fn prism(&self, model: &mut Model, ring: &[DVec2], [from, to]: [f64; 2], name: &str, grain: DVec2) -> Result<u64, &'static str> {
        let at = |p: &DVec2| self.origin + self.out * p.x + DVec3::Z * p.y;
        let ring: Vec<DVec3> = ring.iter().map(|p| at(p) + self.along * from).collect();
        let grain = if grain == DVec2::ZERO { self.along } else { self.out * grain.x + DVec3::Z * grain.y };
        model.add_prism(&ring, self.along * (to - from), name, grain)
    }
}

/// A rafter in section: its middle line z = height - slope * x.
struct Rafter {
    id: u64,
    slope: f64,
    height: f64,
    depth: f64,
    /// Its middle and half width along the building.
    y: f64,
    half: f64,
    /// Level position of the upper end of the middle line.
    top: f64,
    lowest: f64,
}

fn block(x: [f64; 2], z: [f64; 2]) -> [DVec2; 4] {
    [DVec2::new(x[0], z[0]), DVec2::new(x[1], z[0]), DVec2::new(x[1], z[1]), DVec2::new(x[0], z[1])]
}
fn round(at: DVec2, across: f64) -> Vec<DVec2> {
    (0..16).map(|i| at + DVec2::from_angle(i as f64 * std::f64::consts::TAU / 16.) * across * 0.5).collect()
}

impl Model {
    fn long_axis(&self, id: u64) -> Option<DVec3> {
        let part = PartBox::smallest(self, &self.objects.get(&id)?.entities)?;
        Some(part.axes[(part.bounds.1 - part.bounds.0).max_position()])
    }

    fn part_points(&self, id: u64) -> Vec<DVec3> {
        self.objects[&id].entities.iter().flat_map(|e| entity_vertices(self, *e)).collect::<BTreeSet<_>>()
            .into_iter().map(|v| self.vertices[&v].position).collect()
    }

    /// Tell rafters, wall plates and tie beams apart by the way they lie.
    pub fn knekt_roles(&self, parts: &BTreeSet<u64>) -> Result<KnektRoles, &'static str> {
        let choose = tr!("core.knekt.choose_rafters_a_wall_plate_and_tie_beams");
        if parts.iter().any(|id| self.entity_in_context(*id) != Some(*id) || !self.is_board_object(*id)) {
            return Err(tr!("core.knekt.choose_timbers_that_lie_side_by_side_not_in_groups"));
        }
        let axes: Vec<(u64, DVec3)> = parts.iter().map(|id| Some((*id, self.long_axis(*id)?))).collect::<Option<_>>().ok_or(choose)?;
        let sloping = |a: &DVec3| (0.17..0.985).contains(&a.z.abs());
        let across = axes.iter().find(|(_, a)| sloping(a)).ok_or(choose)?.1.with_z(0.).normalize();
        let mut roles = KnektRoles::default();
        for (id, axis) in axes {
            let level = axis.z.abs() < 0.02;
            let with = axis.with_z(0.).normalize_or_zero().dot(across).abs();
            if sloping(&axis) && with > 0.9998 {
                roles.rafters.push(id);
            } else if level && with < 0.02 {
                roles.plates.push(id);
            } else if level && with > 0.9998 {
                roles.tie_beams.push(id);
            } else {
                return Err(choose);
            }
        }
        if roles.plates.is_empty() || roles.tie_beams.is_empty() { Err(choose) } else { Ok(roles) }
    }

    /// Cut `cutter` out of a part or fuse it on, and use the cutter up. The part keeps
    /// its name, material, grain, tag and finish, but gets a new id.
    fn work_part(&mut self, part: &mut u64, cutter: u64, operation: SolidOperation) -> Result<(), &'static str> {
        let old = self.objects[part].clone();
        let grain = old.grain_axis.map(|g| old.transform.unwrap_or_default().linear() * g);
        let tag = self.entity_tags.get(part).copied();
        let made = self.boolean_solids(cutter, *part, operation)?;
        let [new] = made.into_iter().filter(|id| self.objects.contains_key(id)).collect::<Vec<_>>()[..] else {
            return Err(tr!("core.knekt.there_is_no_room_for_the_knekts"));
        };
        if self.objects.contains_key(&cutter) {
            self.erase(&BTreeSet::from([cutter]));
        }
        let object = self.objects.get_mut(&new).ok_or(tr!("core.solids.the_result_cannot_form_a_valid_closed_solid"))?;
        object.name = old.name;
        object.surface_treatment = old.surface_treatment;
        object.surface_treatment_customized = old.surface_treatment_customized;
        object.stock_material = old.stock_material;
        object.stock_material_id = old.stock_material_id;
        object.cut_allowance_tenths_mm = old.cut_allowance_tenths_mm;
        object.outliner_order = old.outliner_order;
        if grain.is_some() {
            self.set_grain_direction(new, grain)?;
        }
        if tag.is_some() {
            self.assign_tag(&BTreeSet::from([new]), tag)?;
        }
        *part = new;
        Ok(())
    }

    /// Give every chosen rafter a knekt and a tass, with one rail for each side of the
    /// roof, and cut the joints. Rafters are cut off level where they stand on the tass.
    pub fn add_knekts(&mut self, parts: &BTreeSet<u64>, settings: &KnektSettings) -> Result<KnektRow, &'static str> {
        if !settings.valid() {
            return Err(tr!("core.knekt.these_sizes_do_not_fit_together"));
        }
        let roles = self.knekt_roles(parts)?;
        if self.selection_locked(parts) {
            return Err(tr!("core.modeling.unlock_the_selection_before_editing_it"));
        }
        let mut next = self.clone();
        let mut row = KnektRow { tie_beams: roles.tie_beams.clone(), ..Default::default() };
        // The way down the roof tells the two sides apart.
        let down = |id: &u64| {
            let a = self.long_axis(*id).unwrap();
            (a * -a.z.signum()).with_z(0.).normalize()
        };
        let first = down(&roles.rafters[0]);
        let (a, b): (Vec<u64>, Vec<u64>) = roles.rafters.iter().partition(|id| down(id).dot(first) > 0.);
        for (rafters, out) in [(a, first), (b, -first)] {
            if !rafters.is_empty() {
                next.add_knekt_side(&rafters, &roles.plates, out, settings, &mut row)?;
            }
        }
        next.validate().map_err(|_| tr!("core.solids.the_result_cannot_be_represented_as_valid_planar"))?;
        *self = next;
        Ok(row)
    }

    fn add_knekt_side(&mut self, rafters: &[u64], plates: &[u64], out: DVec3, settings: &KnektSettings, row: &mut KnektRow) -> Result<(), &'static str> {
        let no_room = tr!("core.knekt.there_is_no_room_for_the_knekts");
        let along = DVec3::Z.cross(out);
        let mut section = Section { origin: DVec3::ZERO, out, along };
        let bounds = |model: &Model, section: &Section, id: u64| model.part_points(id).into_iter().map(|p| section.flat(p))
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let rafter = |model: &Model, section: &Section, id: u64| {
            let mut a = model.long_axis(id).unwrap();
            a *= -a.z.signum();
            let (run, fall) = (a.dot(out), -a.z);
            let normal = DVec2::new(fall, run);
            let points: Vec<DVec3> = model.part_points(id).into_iter().map(|p| section.flat(p)).collect();
            let span = |f: &dyn Fn(&DVec3) -> f64| points.iter().map(f).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let (under, over) = span(&|p| DVec2::new(p.x, p.z).dot(normal));
            let (y0, y1) = span(&|p| p.y);
            let slope = fall / run;
            // The middle line ends where a plumb or square cut meets it, half-way between the end's corners.
            let end = |sign: f64| {
                let far = points.iter().map(|p| sign * DVec2::new(p.x, p.z).dot(DVec2::new(run, -fall))).fold(f64::NEG_INFINITY, f64::max);
                let corner = |side: f64| points.iter().filter(|p| (DVec2::new(p.x, p.z).dot(normal) - side).abs() < (over - under) * 0.05)
                    .map(|p| sign * DVec2::new(p.x, p.z).dot(DVec2::new(run, -fall))).fold(f64::NEG_INFINITY, f64::max);
                let (a, b) = (corner(under), corner(over));
                sign * if a.is_finite() && b.is_finite() { (a + b) * 0.5 } else { far }
            };
            let middle = (under + over) * 0.5;
            Rafter {
                id, slope, height: middle / run, depth: over - under, y: (y0 + y1) * 0.5, half: (y1 - y0) * 0.5,
                top: middle * normal.x + end(-1.) * run,
                lowest: span(&|p| p.z).0,
            }
        };
        // The plate these rafters come down to.
        let lead = rafter(self, &section, rafters[0]);
        let plate_off = |id: &u64| {
            let (lo, hi) = bounds(self, &section, *id);
            (lead.height - lead.slope * (lo.x + hi.x) * 0.5 - hi.z).abs()
        };
        let nearest = *plates.iter().min_by(|a, b| plate_off(a).total_cmp(&plate_off(b))).unwrap();
        let (lo, hi) = bounds(self, &section, nearest);
        section.origin = out * ((lo.x + hi.x) * 0.5);
        let half_plate = (hi.x - lo.x) * 0.5;
        // A plate in several lengths is one line of timber.
        let reach = plates.iter().map(|id| bounds(self, &section, *id))
            .filter(|(l, h)| ((l.x + h.x) * 0.5).abs() < 0.01 && (h.z - hi.z).abs() < 0.01)
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], (l, h)| [a.min(l.y), b.max(h.y)]);
        let ties: Vec<(DVec3, DVec3)> = row.tie_beams.iter().map(|id| bounds(self, &section, *id)).collect();
        let beam_top = ties[0].1.z;
        if ties.iter().any(|(_, h)| (h.z - beam_top).abs() > 0.002) {
            return Err(tr!("core.knekt.the_tie_beams_must_be_level_with_each_other"));
        }
        let rafters: Vec<Rafter> = rafters.iter().map(|id| rafter(self, &section, *id)).collect();
        let r = &rafters[0];
        if rafters.iter().any(|o| (o.slope.atan() - r.slope.atan()).abs() > 0.003 || (o.height - r.height).abs() > 0.003 || (o.depth - r.depth).abs() > 0.003) {
            return Err(tr!("core.knekt.the_rafters_on_one_side_must_lie_in_one_plane"));
        }

        // Tass: notched down over the plate; the rafter stands on it.
        let (z0, z1) = (hi.z - settings.cog, hi.z - settings.cog + settings.piece[1]);
        let foot = (r.height - z1) / r.slope;
        let half_foot = r.depth * 0.5 * (1. + 1. / (r.slope * r.slope)).sqrt();
        if rafters.iter().any(|r| r.lowest > z1 - 0.001) {
            return Err(tr!("core.knekt.the_rafters_must_reach_down_to_the_wall_plate"));
        }
        let outer = (half_plate + settings.out).max(foot + half_foot + 0.04);
        // Rail and knekt.
        let rail_x = [-settings.inside, settings.rail[0] - settings.inside];
        let rail_z = [beam_top - settings.sink, beam_top - settings.sink + settings.rail[1]];
        if rail_z[1] + 0.02 > z0 || rail_x[1] > -half_plate || rail_x[1] > foot - half_foot
            || ties.iter().any(|(l, h)| l.x > rail_x[0] - 0.05 || h.x < rail_x[1]) {
            return Err(no_room);
        }
        let meet = DVec2::new(r.top * settings.along, r.height - r.slope * r.top * settings.along);
        let stand = DVec2::new(rail_x[0], (rail_z[1] + beam_top) * 0.5);
        if meet.y <= z1 || meet.x >= stand.x + 0.5 * (meet.y - stand.y) {
            return Err(no_room);
        }
        let lean = (meet.x - stand.x) / (meet.y - stand.y);
        let half_knekt = settings.knekt[1] * 0.5 * lean.hypot(1.);
        // A point on the knekt's inner (-1) or outer (1) side at a height.
        let side = |z: f64, q: f64| DVec2::new(stand.x + lean * (z - stand.y) + q * half_knekt, z);
        // Under the rafter, `into` deep.
        let under = |x: f64, into: f64| r.height - r.slope * x - (r.depth * 0.5 - into) * r.slope.hypot(1.);
        let head = |q: f64| {
            let x = (stand.x + q * half_knekt + lean * (under(0., 0.) - stand.y)) / (1. + lean * r.slope);
            DVec2::new(x, under(x, 0.))
        };
        let (head_in, head_out) = (head(-1.), head(1.));
        let hanging = rail_z[0] - settings.hang;
        if side(hanging.min(beam_top), -1.).x > rail_x[0] - 0.02 || side(rail_z[1], 1.).x < rail_x[0] + 0.02 || head_in.y < z1 {
            return Err(tr!("core.knekt.these_sizes_do_not_fit_together"));
        }
        let (middle, half_head) = ((head_in.x + head_out.x) * 0.5, (head_out.x - head_in.x) * 0.5);
        let tenon_x = [middle - 0.44 * half_head, middle + 0.61 * half_head];
        let tenon_deep = (r.depth * 0.4).min(0.07);
        let head_tenon = |down: f64| [
            DVec2::new(tenon_x[0], under(tenon_x[0], -down)), DVec2::new(tenon_x[1], under(tenon_x[1], -down)),
            DVec2::new(tenon_x[1], under(tenon_x[1], tenon_deep)), DVec2::new(tenon_x[0], under(tenon_x[0], tenon_deep)),
        ];
        // The foot's tenon sits inwards, so that wood is left outside it to take the push.
        let foot_x = [foot - 0.71 * half_foot, foot + 0.29 * half_foot];
        let foot_deep = ((settings.piece[1] - settings.cog) * 0.6).min(0.07);
        // Half dovetail: straight above, the lower edge falls inwards.
        let rise = settings.piece[1] * 0.2;
        let lower = |x: f64| {
            let (a, b) = (side(z0, -1.), side(z0 + rise, 1.));
            DVec2::new(x, a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x))
        };
        let inner = side((z0 + z1) * 0.5, -1.).x - settings.past;
        let lap_x = [side(z1, -1.).x.min(side(z0, -1.).x) - 0.03, side(z1, 1.).x.max(side(z0, 1.).x) + 0.03];
        let peg_at = side((z0 + z1) * 0.5, 0.);
        let foot_peg_at = DVec2::new((foot_x[0] + foot_x[1]) * 0.5, z1 - foot_deep * 0.5);
        let (thin, wide) = (settings.piece[0].min(settings.knekt[0]) / 6., settings.piece[0].max(settings.knekt[0]) * 0.5 + 0.01);
        let peg_name = tr!("core.knekt.peg");

        for r in &rafters {
            let y = |a: f64, b: f64| [r.y + a, r.y + b];
            let mut rafter = r.id;
            let cut = section.prism(self, &block([foot - half_foot - 0.05, foot + half_foot + 3.], [r.lowest - 0.05, z1]), y(-r.half - 0.01, r.half + 0.01), "cut", DVec2::X)?;
            self.work_part(&mut rafter, cut, SolidOperation::Trim)?;
            let tenon = section.prism(self, &block(foot_x, [z1 - foot_deep, z1 + 0.005]), y(-thin, thin), "tenon", DVec2::X)?;
            self.work_part(&mut rafter, tenon, SolidOperation::Union)?;
            let cut = section.prism(self, &head_tenon(0.01), y(-thin, thin), "cut", DVec2::X)?;
            self.work_part(&mut rafter, cut, SolidOperation::Trim)?;

            let half = settings.knekt[0] * 0.5;
            let on_beam = ties.iter().any(|(l, h)| l.y < r.y + half - 1e-4 && h.y > r.y - half + 1e-4);
            let low = if on_beam { beam_top } else { hanging };
            let outline = [side(low, -1.), DVec2::new(rail_x[0], low), DVec2::new(rail_x[0], rail_z[1]), side(rail_z[1], 1.), head_out, head_in];
            let mut knekt = section.prism(self, &outline, y(-half, half), tr!("core.knekt.knekt"), meet - stand)?;
            let tenon = section.prism(self, &head_tenon(0.005), y(-thin, thin), "tenon", DVec2::X)?;
            self.work_part(&mut knekt, tenon, SolidOperation::Union)?;
            let lap = [lower(lap_x[0]), lower(lap_x[1]), DVec2::new(lap_x[1], z1), DVec2::new(lap_x[0], z1)];
            let cut = section.prism(self, &lap, y(0., wide), "cut", DVec2::X)?;
            self.work_part(&mut knekt, cut, SolidOperation::Trim)?;

            let half = settings.piece[0] * 0.5;
            let mut tass = section.prism(self, &block([inner, outer], [z0, z1]), y(-half, half), tr!("core.knekt.tass"), DVec2::X)?;
            let below = [side(z0 - 0.02, -1.), side(z0 - 0.02, 1.), side(z0 + rise, 1.), side(z0, -1.)];
            for (ring, across) in [
                (block([-half_plate, half_plate], [z0 - 0.02, hi.z]).to_vec(), y(-wide, wide)),
                (vec![side(z0 - 0.02, -1.), side(z0 - 0.02, 1.), side(z1 + 0.02, 1.), side(z1 + 0.02, -1.)], y(-wide, 0.)),
                (below.to_vec(), y(0., wide)),
                (block(foot_x, [z1 - foot_deep, z1 + 0.02]).to_vec(), y(-thin, thin)),
            ] {
                let cut = section.prism(self, &ring, across, "cut", DVec2::X)?;
                self.work_part(&mut tass, cut, SolidOperation::Trim)?;
            }
            for (at, size, through) in [(peg_at, settings.peg, &mut knekt), (foot_peg_at, settings.peg * 0.8, &mut rafter)] {
                let ring = round(at, size);
                for part in [through, &mut tass] {
                    let cut = section.prism(self, &ring, y(-wide - 0.02, wide + 0.02), "cut", DVec2::ZERO)?;
                    self.work_part(part, cut, SolidOperation::Trim)?;
                }
                row.pegs.push(section.prism(self, &ring, y(-wide, wide), peg_name, DVec2::ZERO)?);
            }
            row.knekts.push(knekt);
            row.tassar.push(tass);
            row.rafters.push(rafter);
        }
        row.rails.push(section.prism(self, &block(rail_x, rail_z), reach, tr!("core.knekt.rail"), DVec2::ZERO)?);
        for (tie, (l, h)) in row.tie_beams.iter_mut().zip(&ties) {
            if h.y > reach[0] && l.y < reach[1] && settings.sink > 0. {
                let cut = section.prism(self, &block(rail_x, [rail_z[0], beam_top + 0.02]), [l.y - 0.02, h.y + 0.02], "cut", DVec2::ZERO)?;
                self.work_part(tie, cut, SolidOperation::Trim)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_contact::PartSolid;

    const A: f64 = 5.;
    const RIDGE: f64 = 4.;

    fn part(m: &mut Model, ring: &[(f64, f64)], y: [f64; 2], name: &str) -> u64 {
        let ring: Vec<DVec3> = ring.iter().map(|p| DVec3::new(p.0, y[0], p.1)).collect();
        m.add_prism(&ring, DVec3::Y * (y[1] - y[0]), name, DVec3::X).unwrap()
    }
    fn rafter(m: &mut Model, sign: f64, y: f64) -> u64 {
        // 175 deep around the line from the wall to the ridge, cut plumb there, with a tail outside.
        let length = A.hypot(RIDGE);
        let up = 0.0875 * length / A;
        let tail = 0.45 * A / length;
        let z = |x: f64| RIDGE * (1. - x / A);
        let ring = [(0., z(0.) - up), (A + tail, z(A + tail) - up), (A + tail, z(A + tail) + up), (0., z(0.) + up)].map(|(x, z)| (x * sign, z));
        part(m, &ring, [y - 0.075, y + 0.075], "Rafter")
    }
    /// The trial: half span 5 m, ridge 4 m, four pairs in a 4 m bay, tie beams 60 cm below the plate.
    fn barn() -> (Model, BTreeSet<u64>) {
        let mut m = Model::default();
        let mut parts = BTreeSet::new();
        for i in 0..4 {
            for sign in [1., -1.] {
                parts.insert(rafter(&mut m, sign, i as f64 * 4. / 3.));
            }
        }
        for sign in [1., -1.] {
            parts.insert(part(&mut m, &[(sign * (A - 0.1), -0.325), (sign * (A + 0.1), -0.325), (sign * (A + 0.1), -0.125), (sign * (A - 0.1), -0.125)], [-0.6, 4.6], "Wall plate"));
        }
        for y in [0., 4.] {
            parts.insert(part(&mut m, &[(-4.9, -0.975), (4.9, -0.975), (4.9, -0.725), (-4.9, -0.725)], [y - 0.1, y + 0.1], "Tie beam"));
        }
        (m, parts)
    }
    fn solids(m: &Model) -> Vec<(u64, PartSolid)> {
        m.objects.keys().map(|id| (*id, PartSolid::new(m, *id).unwrap())).collect()
    }
    fn shared(a: &PartSolid, b: &PartSolid) -> f64 {
        a.shared_with(b).unwrap().map_or(0., |s| s.volume)
    }

    #[test]
    fn a_whole_row_is_made_and_fits() {
        let (mut m, parts) = barn();
        let row = m.add_knekts(&parts, &KnektSettings::default()).unwrap();
        assert_eq!((row.knekts.len(), row.tassar.len(), row.pegs.len(), row.rails.len(), row.rafters.len(), row.tie_beams.len()), (8, 8, 16, 2, 8, 2));
        assert_eq!(m.objects.len(), 12 + 34);
        let parts = solids(&m);
        for (i, (a, x)) in parts.iter().enumerate() {
            for (b, y) in &parts[i + 1..] {
                assert!(shared(x, y) < 1e-9, "{} and {} overlap by {}", m.objects[a].name, m.objects[b].name, shared(x, y));
            }
        }
        let solid = |id: u64| &parts.iter().find(|p| p.0 == id).unwrap().1;
        for i in 0..8 {
            let rail = row.rails[usize::from(i >= 4)];
            for other in [row.rafters[i], row.tassar[i], rail] {
                assert!(solid(row.knekts[i]).distance_to(solid(other), 0., 1.) < 1e-6, "{i} {}", m.objects[&other].name);
            }
            assert!(solid(row.rafters[i]).distance_to(solid(row.tassar[i]), 0., 1.) < 1e-6);
        }
        // Names, and the grain along the knekt: 76.8 degrees.
        let lean = m.objects[&row.knekts[0]].grain_axis.unwrap();
        assert!((lean.z.abs().asin().to_degrees() - 76.8).abs() < 0.1, "{lean}");
        assert!(row.rafters.iter().all(|id| m.objects[id].name == "Rafter"));
        m.validate().unwrap();
    }

    #[test]
    fn the_foot_stands_on_rail_and_beam_and_hangs_between_them() {
        let (mut m, parts) = barn();
        let row = m.add_knekts(&parts, &KnektSettings::default()).unwrap();
        let level = |m: &Model, id: u64, z: f64| -> f64 {
            m.objects[&id].entities.iter().filter_map(|e| m.faces.get(e))
                .filter(|f| f.vertices.iter().all(|v| (m.vertices[v].position.z - z).abs() < 1e-6))
                .map(|f| m.face_area(f)).sum::<f64>() / 0.15
        };
        let mut hanging = 0;
        for id in &row.knekts {
            assert!((level(&m, *id, -0.6) - 0.062).abs() < 0.001, "{}", level(&m, *id, -0.6));
            let lowest = m.part_points(*id).iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
            if (lowest + 0.725).abs() < 1e-6 {
                assert!((level(&m, *id, -0.725) - 0.062).abs() < 0.001, "{}", level(&m, *id, -0.725));
            } else {
                assert!((lowest - (-0.75 - 0.06)).abs() < 1e-6, "{lowest}");
                hanging += 1;
            }
        }
        assert_eq!(hanging, 4);
    }

    #[test]
    fn the_triangle_holds_and_the_roof_lifts_off() {
        let (mut m, parts) = barn();
        let row = m.add_knekts(&parts, &KnektSettings::default()).unwrap();
        let all = solids(&m);
        let solid = |id: u64| &all.iter().find(|p| p.0 == id).unwrap().1;
        let moved = |id: u64, by: DVec3| {
            let mut m = m.clone();
            m.move_selection(&BTreeSet::from([id]), by).unwrap();
            PartSolid::new(&m, id).unwrap()
        };
        let plate = *m.objects.iter().find(|(id, o)| o.name == "Wall plate" && solid(**id).lo.x > 0.).unwrap().0;
        for i in 0..8 {
            // The right-hand side; the left mirrors it.
            if solid(row.rafters[i]).hi.x > 1. {
                assert!(shared(&moved(row.tassar[i], DVec3::X * 0.003), solid(plate)) > 1e-6);
                assert!(shared(&moved(row.rafters[i], DVec3::X * 0.003), solid(row.tassar[i])) > 1e-6);
                assert!(shared(&moved(row.tassar[i], DVec3::X * 0.003), solid(row.knekts[i])) > 1e-6);
            }
        }
        // First the rafters, then knekts and tassar together.
        for lift in [0.003, 0.05, 0.2] {
            for i in [0, 1, 7] {
                let rafter = moved(row.rafters[i], DVec3::Z * lift);
                assert!(shared(&rafter, solid(row.tassar[i])) < 1e-9 && shared(&rafter, solid(row.knekts[i])) < 1e-9);
                for part in [row.knekts[i], row.tassar[i]] {
                    let part = moved(part, DVec3::Z * lift);
                    for (id, below) in &all {
                        if row.rails.contains(id) || row.tie_beams.contains(id) || m.objects[id].name == "Wall plate" {
                            assert!(shared(&part, below) < 1e-9);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn roles_do_not_depend_on_how_the_building_is_turned() {
        for degrees in [0., 90., 30.] {
            let (mut m, parts) = barn();
            m.rotate_selection(&parts, DVec3::new(1., 2., 0.), DVec3::Z, degrees).unwrap();
            let roles = m.knekt_roles(&parts).unwrap();
            assert_eq!((roles.rafters.len(), roles.plates.len(), roles.tie_beams.len()), (8, 2, 2));
            let row = m.add_knekts(&parts, &KnektSettings::default()).unwrap();
            assert_eq!(row.knekts.len(), 8);
        }
    }

    #[test]
    fn one_side_only_keeps_what_the_parts_had_and_leaves_linked_copies_alone() {
        let (mut m, parts) = barn();
        let roles = m.knekt_roles(&parts).unwrap();
        // The right-hand side, whose first rafter has a hole and a linked copy far away.
        let mut chosen: BTreeSet<u64> = roles.plates.iter().chain(&roles.tie_beams).copied().collect();
        chosen.extend(roles.rafters.iter().step_by(2));
        let mut first = roles.rafters[0];
        chosen.remove(&first);
        let hole = part(&mut m, &[(2.4, 1.), (2.6, 1.), (2.6, 3.), (2.4, 3.)], [-0.02, 0.02], "hole");
        m.work_part(&mut first, hole, SolidOperation::Trim).unwrap();
        assert_eq!(m.objects[&first].name, "Rafter");
        let volume = m.solid_volume(first).unwrap();
        let first = m.make_object(&m.objects[&first].entities.clone(), true, "Rafter").unwrap();
        let copy = m.copy_entities(&BTreeSet::from([first]));
        let peer = *m.paste_entities(&copy, DVec3::Y * 20.).first().unwrap();
        chosen.insert(first);
        let row = m.add_knekts(&chosen, &KnektSettings::default()).unwrap();
        assert_eq!((row.knekts.len(), row.rails.len()), (4, 1));
        assert!((m.solid_volume(peer).unwrap() - volume).abs() < 1e-9);
        let hollow = row.rafters.iter().filter(|id| m.objects[id].entities.iter().filter_map(|e| m.faces.get(e)).any(|f| !f.holes.is_empty())).count();
        assert!(hollow >= 1);
    }

    #[test]
    fn what_does_not_fit_is_refused_and_changes_nothing() {
        let (m, parts) = barn();
        let settings = KnektSettings::default();
        let refuse = |m: &Model, parts: &BTreeSet<u64>, settings: &KnektSettings| {
            let mut after = m.clone();
            let message = after.add_knekts(parts, settings).unwrap_err();
            assert_eq!(&after, m);
            message
        };
        let roles = m.knekt_roles(&parts).unwrap();
        let without = |ids: &[u64]| parts.iter().copied().filter(|id| !ids.contains(id)).collect::<BTreeSet<_>>();
        let choose = tr!("core.knekt.choose_rafters_a_wall_plate_and_tie_beams");
        for ids in [&roles.rafters, &roles.plates, &roles.tie_beams] {
            assert_eq!(refuse(&m, &without(ids), &settings), choose);
        }
        let no_room = tr!("core.knekt.there_is_no_room_for_the_knekts");
        assert_eq!(refuse(&m, &parts, &KnektSettings { inside: 0.2, ..settings }), no_room);
        assert!(!KnektSettings { peg: 0.2, ..settings }.valid());
        let mut high = m.clone();
        high.move_selection(&roles.tie_beams.iter().copied().collect(), DVec3::Z).unwrap();
        assert_eq!(refuse(&high, &parts, &settings), no_room);
        let mut bent = m.clone();
        bent.rotate_selection(&BTreeSet::from([roles.rafters[2]]), DVec3::new(0., 0., 4.), DVec3::Y, 3.).unwrap();
        assert_eq!(refuse(&bent, &parts, &settings), tr!("core.knekt.the_rafters_on_one_side_must_lie_in_one_plane"));
        let mut grouped = m.clone();
        let group = grouped.make_object(&roles.rafters.iter().copied().collect(), false, "Roof").unwrap();
        let mut chosen = without(&roles.rafters);
        chosen.insert(group);
        assert_eq!(refuse(&grouped, &chosen, &settings), tr!("core.knekt.choose_timbers_that_lie_side_by_side_not_in_groups"));
        let mut locked = m.clone();
        locked.locked.insert(roles.rafters[0]);
        refuse(&locked, &parts, &settings);
    }
}
