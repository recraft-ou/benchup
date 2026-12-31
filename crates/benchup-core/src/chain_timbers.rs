//! Timbers placed by a chain guide: straight braces near it and curved timbers
//! along it. A guide to placing timbers, not a strength calculation.
use crate::chain::{ChainPlane, Outline};
use crate::{DVec2, DVec3, Model};
use std::collections::BTreeSet;

/// A chain is often drawn on the face of a frame; parts this close to its plane belong to that frame.
const NEAR: f64 = 0.3;
/// Straight pieces in a curved timber that follows the whole chain.
const CURVE_PIECES: f64 = 48.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BraceSlope {
    /// Rise : run : slope, and the rise over the run.
    Ratio(&'static str, f64),
    Best,
}

impl BraceSlope {
    /// `None` for the best fitting angle, which has no traditional name.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::Ratio(name, _) => Some(name),
            Self::Best => None,
        }
    }
}

/// Traditional slopes that can be laid out with a rule.
pub const SLOPES: [BraceSlope; 7] = [
    BraceSlope::Ratio("5:12:13", 5. / 12.),
    // The rise of a triangle with sides 3 and 3 over a base of 5.
    BraceSlope::Ratio("3-5-3", 0.663_324_958_071_079_9),
    BraceSlope::Ratio("3:4:5", 3. / 4.),
    BraceSlope::Ratio("1:1", 1.),
    BraceSlope::Ratio("4:3:5", 4. / 3.),
    BraceSlope::Ratio("12:5:13", 12. / 5.),
    BraceSlope::Best,
];

/// A straight brace between the two timbers a chain runs free between.
#[derive(Clone, Debug, PartialEq)]
pub struct BraceProposal {
    pub slope: BraceSlope,
    /// From level.
    pub degrees: f64,
    /// The largest distance from the chain between the two timbers.
    pub off: f64,
    /// The brace's middle line, from the middle of the one timber to the middle of the other.
    pub axis: [DVec3; 2],
    pub between: [u64; 2],
    /// The middle of the stretch where the chain runs free.
    pub at: DVec3,
    /// Where that stretch begins and ends.
    pub free: [DVec3; 2],
    /// The brace seen from the side, half-way through its width.
    pub outline: Vec<DVec3>,
}

struct Timber {
    id: u64,
    outline: Outline,
}

/// The stretches of the line `at + t * along` inside an outline.
fn runs(outline: &Outline, at: DVec2, along: DVec2) -> Vec<(f64, f64)> {
    let mut found: Vec<(f64, f64)> = outline.triangles.iter().filter_map(|t| {
        let turn = (t[1] - t[0]).perp_dot(t[2] - t[0]);
        if turn.abs() <= 1e-12 {
            return None;
        }
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        for i in 0..3 {
            let edge = (t[(i + 1) % 3] - t[i]) * turn.signum();
            let (start, change) = (edge.perp_dot(at - t[i]), edge.perp_dot(along));
            if change.abs() < 1e-12 {
                if start < -1e-9 {
                    return None;
                }
            } else if change > 0. {
                lo = lo.max(-start / change);
            } else {
                hi = hi.min(-start / change);
            }
        }
        (hi > lo).then_some((lo, hi))
    }).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for run in found {
        match merged.last_mut() {
            Some(last) if run.0 <= last.1 + 1e-7 => last.1 = last.1.max(run.1),
            _ => merged.push(run),
        }
    }
    merged
}

/// The run in `a` and the later run in `b` whose gap lies nearest to `middle`.
fn gap(a: &Outline, b: &Outline, at: DVec2, along: DVec2, middle: f64) -> Option<[(f64, f64); 2]> {
    let b = runs(b, at, along);
    runs(a, at, along).into_iter()
        .flat_map(|x| b.iter().map(move |y| [x, *y]))
        .filter(|[x, y]| x.1 < y.0)
        .min_by(|p, q| {
            let off = |[x, y]: &[(f64, f64); 2]| ((x.1 + y.0) * 0.5 - middle).abs();
            off(p).total_cmp(&off(q))
        })
}

/// The search for one brace: the chain, the two timbers, and what else is in the way.
struct Bay<'a> {
    plane: ChainPlane,
    chain: Vec<DVec2>,
    /// The free stretch between the timbers, as places on the chain.
    free: [usize; 2],
    /// -1 when the brace goes down from the first timber, 1 when it goes up.
    up: f64,
    /// Half-way through the thickness the two timbers share.
    out: f64,
    ends: [&'a Timber; 2],
    others: Vec<&'a Timber>,
    depth: f64,
}

struct Fit {
    off: f64,
    shift: f64,
    gap: [(f64, f64); 2],
}

impl Bay<'_> {
    fn middle(&self) -> DVec2 {
        self.chain[(self.free[0] + self.free[1]) / 2]
    }
    fn direction(&self, degrees: f64) -> DVec2 {
        let r = degrees.to_radians();
        DVec2::new(r.cos(), self.up * r.sin())
    }
    fn proposal(&self, slope: BraceSlope, degrees: f64, fit: &Fit) -> Option<BraceProposal> {
        let along = self.direction(degrees);
        let [a, b] = fit.gap;
        let on = |t: f64| self.plane.space(along.perp() * fit.shift + along * t, self.out);
        Some(BraceProposal {
            slope, degrees, off: fit.off,
            axis: [on((a.0 + a.1) * 0.5), on((b.0 + b.1) * 0.5)],
            between: self.ends.map(|t| t.id),
            at: self.plane.space(self.middle(), 0.),
            free: self.free.map(|i| self.plane.space(self.chain[i], 0.)),
            outline: self.outline(along, fit.shift)?.into_iter().map(|p| self.plane.space(p, self.out)).collect(),
        })
    }
    /// The brace along `along`, `shift` to its left, when it reaches both timbers and is free between them.
    fn fit(&self, along: DVec2, shift: f64, limit: f64) -> Option<Fit> {
        let left = along.perp();
        let middle = self.middle().dot(along);
        let [a, b] = self.ends.map(|t| &t.outline);
        let line = |side: f64| gap(a, b, left * (shift + side), along, middle);
        let gap = line(0.)?;
        let (start, end) = (gap[0].1, gap[1].0);
        if end - start < self.depth {
            return None;
        }
        // Brace and chain are compared where they lie straight above each other.
        let at = left * shift;
        let last = self.chain.len() - 1;
        let place = |t: f64| {
            let x = (at + along * t).x;
            ((x - self.chain[0].x) / (self.chain[last].x - self.chain[0].x) * last as f64).clamp(0., last as f64)
        };
        let (from, to) = (place(start), place(end));
        let away = |p: DVec2| (p.dot(left) - shift).abs();
        let off = (from.ceil() as usize..=to.floor() as usize).map(|i| self.chain[i])
            .chain([from, to].map(|t| on(&self.chain, t)))
            .map(away).fold(0., f64::max);
        if off >= limit {
            return None;
        }
        for side in [-0.5, 0., 0.5].map(|s| s * self.depth) {
            let [(_, start), (end, _)] = line(side)?;
            // The timbers must not meet within the brace.
            if end - start < 0.005 {
                return None;
            }
            let at = left * (shift + side);
            if self.others.iter().any(|t| runs(&t.outline, at, along).iter()
                .any(|r| r.1.min(end) - r.0.max(start) > 1e-4)) {
                return None;
            }
        }
        Some(Fit { off, shift, gap })
    }
    fn best(&self, along: DVec2, limit: f64) -> Option<Fit> {
        let left = along.perp();
        let [from, to] = self.free;
        // The best brace can touch the chain a little beside the free stretch.
        let more = (to - from) / 4;
        let (lo, hi) = self.chain[from.saturating_sub(more)..=(to + more).min(self.chain.len() - 1)].iter().map(|p| p.dot(left))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), s| (lo.min(s), hi.max(s)));
        let (mut lo, mut step) = (lo, (hi - lo) / 120.);
        let mut best: Option<Fit> = None;
        for round in 0..4 {
            for i in 0..=if round == 0 { 120 } else { 40 } {
                let limit = best.as_ref().map_or(limit, |b| b.off);
                best = self.fit(along, lo + step * i as f64, limit).or(best);
            }
            // Look closer around the best so far.
            lo = best.as_ref()?.shift - step;
            step /= 20.;
        }
        best
    }
    fn outline(&self, along: DVec2, shift: f64) -> Option<Vec<DVec2>> {
        let left = along.perp();
        let middle = self.middle().dot(along);
        let half = self.depth * 0.5;
        let end_at = |end: usize, side: f64| {
            let [a, b] = self.ends.map(|t| &t.outline);
            let gap = gap(a, b, left * (shift + side), along, middle)?;
            Some(if end == 0 { gap[0].1 } else { gap[1].0 })
        };
        let mut ring = Vec::new();
        for end in [0, 1] {
            let mut sides: Vec<f64> = self.ends[end].outline.triangles.iter().flatten()
                .map(|p| p.dot(left) - shift).filter(|s| s.abs() < half - 1e-4).collect();
            sides.sort_by(f64::total_cmp);
            sides.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
            let mut edge = vec![(-half, end_at(end, -half)?)];
            for side in sides {
                let (before, after) = (end_at(end, side - 1e-6)?, end_at(end, side + 1e-6)?);
                if (before - after).abs() > 1e-5 {
                    edge.extend([(side, before), (side, after)]);
                } else {
                    edge.push((side, (before + after) * 0.5));
                }
            }
            edge.push((half, end_at(end, half)?));
            // Keep only the corners.
            let mut i = 1;
            while i + 1 < edge.len() {
                let [a, b, c] = [edge[i - 1], edge[i], edge[i + 1]].map(|(s, t)| DVec2::new(s, t));
                if ((c - a).perp_dot(b - a) / (c - a).length()).abs() < 1e-5 {
                    edge.remove(i);
                } else {
                    i += 1;
                }
            }
            let points = edge.into_iter().map(|(s, t)| left * (shift + s) + along * t);
            if end == 0 { ring.extend(points.rev()) } else { ring.extend(points) }
        }
        Some(ring)
    }
}

/// The strip `depth` deep around a line, mitred at every point. `plumb` tells
/// which ends are cut straight up and down.
fn strip(mut line: Vec<DVec2>, crown: Option<DVec2>, plumb: [bool; 2], depth: f64) -> Option<Vec<DVec2>> {
    let turn = |l: &[DVec2], i: usize| (l[i] - l[i - 1]).angle_to(l[i + 1] - l[i]).abs();
    // Straight stretches need no points.
    let mut i = 1;
    while i + 1 < line.len() {
        if turn(&line, i) < 1e-6 { line.remove(i); } else { i += 1; }
    }
    loop {
        let last = line.len() - 1;
        let across: Vec<DVec2> = (0..=last).map(|i| (depth * 0.5) * {
            let normal = |i: usize| (line[i + 1] - line[i]).normalize().perp();
            match i {
                0 if plumb[0] => DVec2::Y / normal(0).y,
                0 => normal(0),
                i if i == last && plumb[1] => DVec2::Y / normal(i - 1).y,
                i if i == last => normal(i - 1),
                i => {
                    let (a, b) = (normal(i - 1), normal(i));
                    (a + b) / (1. + a.dot(b))
                }
            }
        }).collect();
        let folded = (0..last).find(|&i| {
            let along = line[i + 1] - line[i];
            [1., -1.].iter().any(|s| (along + (across[i + 1] - across[i]) * *s).dot(along) <= 1e-4 * along.length())
        });
        let Some(i) = folded else {
            let sides = [1., -1.].map(|s| line.iter().zip(&across).map(|(p, a)| *p + *a * s).collect::<Vec<_>>());
            let [upper, lower] = sides;
            return Some(upper.into_iter().chain(lower.into_iter().rev()).collect());
        };
        // Beside a sharp crown the short pieces make room for its mitre; elsewhere the bend is too tight.
        let is_crown = |i: usize| crown.is_some_and(|c| c.distance(line[i]) < 1e-9) && i > 0 && i < last && turn(&line, i) > 0.05;
        if is_crown(i) && i + 1 < last {
            line.remove(i + 1);
        } else if is_crown(i + 1) && i > 0 {
            line.remove(i);
        } else {
            return None;
        }
    }
}

impl Model {
    /// A board with `ring` as one face and `through` as its thickness.
    pub(crate) fn add_prism(&mut self, ring: &[DVec3], through: DVec3, name: &str, grain: DVec3) -> Result<u64, &'static str> {
        let mut drawing = Model::default();
        let closed: Vec<DVec3> = ring.iter().chain(ring.first()).copied().collect();
        drawing.draw_polyline(&closed, false)?;
        let faces: Vec<u64> = drawing.faces.keys().copied().collect();
        let [face] = faces[..] else { return Err(tr!("core.solids.the_result_cannot_form_a_valid_closed_solid")) };
        drawing.push_pull_along(face, through)?;
        let mut next = self.clone();
        let roots = next.paste_entities(&drawing, DVec3::ZERO);
        let id = next.make_object(&roots, false, name).ok_or(tr!("core.modeling.unlock_the_selection_before_editing_it"))?;
        next.solid_volume(id)?;
        next.set_grain_direction(id, Some(grain))?;
        *self = next;
        Ok(id)
    }

    /// The parts a chain can meet, each on its own.
    fn chain_parts(&self, plane: &ChainPlane, parts: Option<&BTreeSet<u64>>) -> Vec<Timber> {
        let hidden = self.hidden_entities();
        let chosen = parts.map(|parts| self.expand_entities(parts));
        self.objects.values()
            .filter(|o| !hidden.contains(&o.id) && self.is_board_object(o.id))
            .filter(|o| chosen.as_ref().map_or_else(|| self.entity_in_context(o.id).is_some(), |c| c.contains(&o.id)))
            .filter_map(|o| Some(Timber { id: o.id, outline: Outline::new(self, &o.entities, plane)? }))
            .filter(|t| parts.is_some() || (t.outline.reach.0 < NEAR && t.outline.reach.1 > -NEAR))
            .collect()
    }

    /// Braces for the place `at` where a chain runs free between two timbers: the traditional slopes, best first,
    /// then the best fitting angle.
    /// `parts` are the timbers to look at; without them all visible ones near the chain's plane.
    pub fn chain_braces(&self, guide: u64, at: DVec3, parts: Option<&BTreeSet<u64>>, depth: f64) -> Result<Vec<BraceProposal>, &'static str> {
        self.with_bay(guide, at, parts, depth, |bay| {
            let mut found: Vec<BraceProposal> = SLOPES.iter().filter_map(|&slope| match slope {
                BraceSlope::Ratio(_, ratio) => {
                    let degrees = ratio.atan().to_degrees();
                    bay.proposal(slope, degrees, &bay.best(bay.direction(degrees), f64::INFINITY)?)
                }
                BraceSlope::Best => {
                    let mut best: Option<(f64, Fit)> = None;
                    for half in 0..=160 {
                        let degrees = half as f64 * 0.5;
                        let limit = best.as_ref().map_or(f64::INFINITY, |b| b.1.off);
                        best = bay.best(bay.direction(degrees), limit).map(|f| (degrees, f)).or(best);
                    }
                    let (degrees, fit) = best?;
                    bay.proposal(slope, degrees, &fit)
                }
            }).collect();
            if found.is_empty() {
                return Err(tr!("core.chain.no_brace_fits_here"));
            }
            // Traditional slopes first; the best fitting angle is always there as well.
            let last = |p: &BraceProposal| p.slope == BraceSlope::Best;
            found.sort_by(|a, b| last(a).cmp(&last(b)).then(a.off.total_cmp(&b.off)));
            Ok(found)
        })
    }

    fn with_bay<T>(&self, guide: u64, at: DVec3, parts: Option<&BTreeSet<u64>>, depth: f64, look: impl FnOnce(&Bay) -> Result<T, &'static str>) -> Result<T, &'static str> {
        let guide = self.guides.get(&guide).filter(|g| g.chain.is_some()).ok_or(tr!("core.chain.choose_a_chain"))?;
        if !(0.001..=10.).contains(&depth) {
            return Err(tr!("core.chain.choose_a_size_that_fits"));
        }
        let plane = guide.chain_plane().unwrap();
        let chain: Vec<DVec2> = guide.points().into_iter().map(|p| plane.flat(p)).collect();
        let timbers = self.chain_parts(&plane, parts);
        let inside = |i: usize| timbers.iter().position(|t| t.outline.distance(chain[i]) == 0.);
        let from = nearest(&chain, plane.flat(at)).round() as usize;
        if inside(from).is_some() {
            return Err(tr!("core.chain.point_where_the_chain_runs_free"));
        }
        let before = (0..from).rev().find_map(|i| Some((i, inside(i)?)));
        let after = (from + 1..chain.len()).find_map(|i| Some((i, inside(i)?)));
        let (Some((i, a)), Some((j, b))) = (before, after) else {
            return Err(tr!("core.chain.the_chain_must_reach_a_timber_both_ways"));
        };
        if a == b {
            return Err(tr!("core.chain.no_brace_fits_here"));
        }
        let ends = [&timbers[a], &timbers[b]];
        let shared = (ends[0].outline.reach.0.max(ends[1].outline.reach.0), ends[0].outline.reach.1.min(ends[1].outline.reach.1));
        if shared.1 - shared.0 < 1e-4 {
            return Err(tr!("core.chain.no_brace_fits_here"));
        }
        let up = if chain[j].y < chain[i].y { -1. } else { 1. };
        look(&Bay {
            plane, chain, free: [i, j], up, out: (shared.0 + shared.1) * 0.5, ends, depth,
            others: timbers.iter().enumerate()
                .filter(|(k, t)| *k != a && *k != b && t.outline.reach.1.min(shared.1) - t.outline.reach.0.max(shared.0) > 1e-4)
                .map(|(_, t)| t).collect(),
        })
    }

    /// Place a proposed brace, `width` through the frame. With `mirror` also the same
    /// brace on the other side, when the chain and the timbers there are the same.
    pub fn add_chain_brace(&mut self, guide: u64, proposal: &BraceProposal, parts: Option<&BTreeSet<u64>>, width: f64, depth: f64, mirror: bool) -> Result<Vec<u64>, &'static str> {
        let chain = self.guides.get(&guide).filter(|g| g.chain.is_some()).ok_or(tr!("core.chain.choose_a_chain"))?.clone();
        if !(0.001..=10.).contains(&width) {
            return Err(tr!("core.chain.choose_a_size_that_fits"));
        }
        let plane = chain.chain_plane().unwrap();
        let mut proposals = vec![proposal.clone()];
        if mirror && chain.chain_mirrors() {
            let middle = (chain.origin + chain.chain.as_ref().unwrap().end) * 0.5;
            let across = |p: DVec3| p - plane.u * (2. * (p - middle).dot(plane.u));
            let [a, b] = proposal.axis.map(across);
            // Not when it is its own mirror image, and only where the same timbers wait.
            if proposal.axis.iter().all(|p| p.distance(a).min(p.distance(b)) > 1e-3) {
                proposals.extend(self.with_bay(guide, across(proposal.at), parts, depth, |bay| {
                    let along = bay.direction(proposal.degrees);
                    let shift = plane.flat(a).dot(along.perp());
                    Ok(bay.fit(along, shift, f64::INFINITY).and_then(|fit| bay.proposal(proposal.slope, proposal.degrees, &fit)))
                }).ok().flatten().filter(|p| p.axis[0].distance(b) < 1e-3 && p.axis[1].distance(a) < 1e-3));
            }
        }
        let mut next = self.clone();
        let made = proposals.iter().map(|p| {
            let ring: Vec<DVec3> = p.outline.iter().map(|q| *q - plane.n * (width * 0.5)).collect();
            next.add_prism(&ring, plane.n * width, tr!("core.chain.brace"), p.axis[1] - p.axis[0])
        }).collect::<Result<_, _>>()?;
        *self = next;
        Ok(made)
    }

    /// Make a curved timber with the chain along its middle, between the places on the
    /// chain nearest to `from` and `to`. An end at the crown is cut plumb.
    pub fn add_chain_timber(&mut self, guide: u64, from: DVec3, to: DVec3, depth: f64, width: f64, mirror: bool) -> Result<Vec<u64>, &'static str> {
        let rings = self.chain_timber_outlines(guide, from, to, depth, mirror)?;
        if !(0.001..=10.).contains(&width) {
            return Err(tr!("core.chain.choose_a_size_that_fits"));
        }
        let through = self.guides[&guide].chain_plane().unwrap().n * width;
        let mut next = self.clone();
        let made = rings.iter().map(|ring| {
            let front: Vec<DVec3> = ring.iter().map(|p| *p - through * 0.5).collect();
            // Upper and lower edge each hold half the points.
            next.add_prism(&front, through, tr!("core.chain.curved_timber"), ring[ring.len() / 2 - 1] - ring[0])
        }).collect::<Result<_, _>>()?;
        *self = next;
        Ok(made)
    }

    /// The curved timbers `add_chain_timber` would make, seen from the side in the chain's plane.
    pub fn chain_timber_outlines(&self, guide: u64, from: DVec3, to: DVec3, depth: f64, mirror: bool) -> Result<Vec<Vec<DVec3>>, &'static str> {
        let guide = self.guides.get(&guide).filter(|g| g.chain.is_some()).ok_or(tr!("core.chain.choose_a_chain"))?;
        let plane = guide.chain_plane().unwrap();
        let points: Vec<DVec2> = guide.points().into_iter().map(|p| plane.flat(p)).collect();
        let last = points.len() - 1;
        let crown = last as f64 / 2.;
        let on = |t: f64| on(&points, t);
        let place = |p: DVec3| {
            let t = nearest(&points, plane.flat(p));
            if on(t).distance(points[last / 2]) < 1e-3 { crown } else { t }
        };
        let (a, b) = (place(from), place(to));
        let (a, b) = (a.min(b), a.max(b));
        if !(0.001..=10.).contains(&depth) || on(a).distance(on(b)) < depth {
            return Err(tr!("core.chain.choose_two_places_further_apart"));
        }
        let make = |a: f64, b: f64| {
            let pieces = (CURVE_PIECES * (b - a) / last as f64).ceil().max(8.);
            let mut places: Vec<f64> = (0..=pieces as usize).map(|i| a + (b - a) * i as f64 / pieces).collect();
            if a < crown && crown < b {
                let near = (b - a) / pieces * 0.6;
                places.retain(|t| *t == a || *t == b || (t - crown).abs() > near);
                places.push(crown);
                places.sort_by(f64::total_cmp);
            }
            let line = places.into_iter().map(on).collect();
            strip(line, Some(points[last / 2]), [a == crown, b == crown], depth)
                .map(|ring| ring.into_iter().map(|p| plane.space(p, 0.)).collect::<Vec<_>>())
                .ok_or(tr!("core.chain.the_bend_is_too_tight_for_this_depth"))
        };
        let mut rings = vec![make(a, b)?];
        // Mirrored only when the timber stays on its own side.
        if mirror && guide.chain_mirrors() && (b <= crown || a >= crown) {
            rings.push(make(last as f64 - b, last as f64 - a)?);
        }
        Ok(rings)
    }
}

/// The point at place `t` on a line of points.
fn on(points: &[DVec2], t: f64) -> DVec2 {
    let i = (t as usize).min(points.len() - 2);
    points[i].lerp(points[i + 1], t - i as f64)
}

/// The place on a line of points nearest to `p`: which piece, and how far along it.
fn nearest(points: &[DVec2], p: DVec2) -> f64 {
    points.windows(2).enumerate().map(|(i, w)| {
        let d = w[1] - w[0];
        let t = ((p - w[0]).dot(d) / d.length_squared()).clamp(0., 1.);
        (w[0].lerp(w[1], t).distance(p), i as f64 + t)
    }).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0., |(_, t)| t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChainSettings;
    use crate::part_contact::PartSolid;

    const A: f64 = 2.7;
    const H: f64 = 2.225;
    const RIDGE: f64 = 3.6;

    /// A timber around the line from `a` to `b`, 150 mm thick behind y = 0.
    fn timber(m: &mut Model, a: (f64, f64), b: (f64, f64), depth: f64, name: &str) -> u64 {
        let (a, b) = (DVec2::new(a.0, a.1), DVec2::new(b.0, b.1));
        let n = (b - a).normalize().perp() * depth * 0.5;
        let ring = [a + n, b + n, b - n, a - n].map(|p| DVec3::new(p.x, 0., p.y));
        m.add_prism(&ring, DVec3::Y * 0.15, name, (b - a).extend(0.)).unwrap()
    }
    /// The trial: rafters 200 deep, collar 180 deep at the crown of the chain.
    fn frame(y: f64, settings: ChainSettings) -> (Model, u64, [u64; 3]) {
        let mut m = Model::default();
        let parts = [timber(&mut m, (-A, 0.), (0., RIDGE), 0.2, "Left"), timber(&mut m, (A, 0.), (0., RIDGE), 0.2, "Right"),
            timber(&mut m, (-1.05, H), (1.05, H), 0.18, "Collar")];
        let guide = m.add_chain(DVec3::new(-A, y, 0.), DVec3::new(A, y, 0.), H, settings).unwrap();
        (m, guide, parts)
    }
    fn on_chain(m: &Model, guide: u64, x: f64) -> DVec3 {
        *m.guides[&guide].points().iter().min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs())).unwrap()
    }
    fn slope<'a>(found: &'a [BraceProposal], name: &str) -> &'a BraceProposal {
        found.iter().find(|p| matches!(p.slope, BraceSlope::Ratio(n, _) if n == name)).unwrap()
    }
    fn contact(m: &Model, a: u64, b: u64) -> (f64, f64) {
        let (a, b) = (PartSolid::new(m, a).unwrap(), PartSolid::new(m, b).unwrap());
        (a.shared_with(&b).unwrap().map_or(0., |s| s.volume), a.distance_to(&b, 0., 1.))
    }

    #[test]
    fn braces_match_the_trial() {
        for y in [0., -0.075, 0.075] {
            let (m, guide, [_, right, collar]) = frame(y, Default::default());
            let found = m.chain_braces(guide, on_chain(&m, guide, 0.9), None, 0.15).unwrap();
            let brace = slope(&found, "3:4:5");
            assert_eq!(brace.between, [collar, right]);
            assert!((brace.axis[0] - DVec3::new(0.552, 0.075, H)).length() < 0.002, "{brace:?}");
            assert!((brace.axis[1].x - 1.648).abs() < 0.002, "{brace:?}");
            assert!((brace.off - 0.038).abs() < 0.001 && (brace.degrees - 36.87).abs() < 0.01, "{brace:?}");
            assert!((slope(&found, "1:1").off - 0.074).abs() < 0.001, "{found:?}");
            let (best, traditional) = found.split_last().unwrap();
            assert!(traditional.windows(2).all(|p| p[0].off <= p[1].off));
            assert!(best.slope == BraceSlope::Best && traditional.iter().all(|p| best.off <= p.off + 1e-6), "{found:?}");
        }
    }

    #[test]
    fn a_placed_brace_fits_against_both_timbers_and_its_mirror_image_too() {
        let (m, guide, [left, right, collar]) = frame(-0.075, Default::default());
        let found = m.chain_braces(guide, on_chain(&m, guide, 0.9), None, 0.15).unwrap();
        for proposal in &found {
            let mut m = m.clone();
            let made = m.add_chain_brace(guide, proposal, None, 0.1, 0.15, true).unwrap();
            assert_eq!(made.len(), 2, "{proposal:?}");
            for (brace, rafter) in made.iter().zip([right, left]) {
                assert!(m.solid_volume(*brace).unwrap() > 0.);
                for other in [collar, rafter] {
                    let (shared, distance) = contact(&m, *brace, other);
                    assert!(shared < 1e-9 && distance < 1e-6, "{proposal:?} {shared} {distance}");
                }
            }
            m.validate().unwrap();
        }
        let mut one = m.clone();
        assert_eq!(one.add_chain_brace(guide, &found[0], None, 0.1, 0.15, false).unwrap().len(), 1);
        // No timbers on the other side: no brace there.
        let mut half = m.clone();
        half.erase(&BTreeSet::from([left]));
        assert_eq!(half.add_chain_brace(guide, &found[0], None, 0.1, 0.15, true).unwrap().len(), 1);
    }

    #[test]
    fn places_without_two_timbers_are_refused() {
        let (mut m, guide, [left, right, _]) = frame(0., Default::default());
        let refused = |m: &Model, x: f64| m.chain_braces(guide, on_chain(m, guide, x), None, 0.15).unwrap_err();
        assert_eq!(refused(&m, 0.), tr!("core.chain.point_where_the_chain_runs_free"));
        let at = on_chain(&m, guide, 0.9);
        assert_eq!(m.chain_braces(guide, at, None, 3.).unwrap_err(), tr!("core.chain.no_brace_fits_here"));
        m.hidden.insert(right);
        assert_eq!(refused(&m, 0.9), tr!("core.chain.the_chain_must_reach_a_timber_both_ways"));
        // Only the chosen parts count.
        assert!(m.chain_braces(guide, on_chain(&m, guide, -0.9), Some(&BTreeSet::from([left])), 0.15).is_err());
    }

    #[test]
    fn a_timber_in_the_way_and_another_frame_behind() {
        let (mut m, guide, _) = frame(0., Default::default());
        let at = on_chain(&m, guide, 0.9);
        let free = m.chain_braces(guide, at, None, 0.15).unwrap();
        // Two metres behind: another bent, not looked at.
        let post = timber(&mut m, (1.2, 0.), (1.2, 1.72), 0.1, "Post");
        m.move_selection(&BTreeSet::from([post]), DVec3::Y * 2.).unwrap();
        assert_eq!(m.chain_braces(guide, at, None, 0.15).unwrap(), free);
        m.move_selection(&BTreeSet::from([post]), DVec3::Y * -2.).unwrap();
        let blocked = m.chain_braces(guide, at, None, 0.15);
        assert!(blocked.map_or(true, |b| b.len() < free.len() || b[0].off > free[0].off));
    }

    #[test]
    fn a_curved_timber_follows_the_chain() {
        for settings in [ChainSettings::default(), ChainSettings { ridge: 0.25, ..Default::default() }, ChainSettings { ridge: 0.9, ..Default::default() },
            ChainSettings { ridge: 1., ..Default::default() }, ChainSettings { own_weight: true, ..Default::default() }] {
            let (mut m, guide, _) = frame(0., settings);
            let made = m.add_chain_timber(guide, DVec3::X * -A, DVec3::X * A, 0.2, 0.15, true).unwrap();
            let [timber] = made[..] else { panic!("crosses the crown: one part") };
            let points = m.guides[&guide].points();
            let length: f64 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
            let volume = m.solid_volume(timber).unwrap();
            assert!((volume / (length * 0.2 * 0.15) - 1.).abs() < 0.005, "{settings:?} {volume}");
            assert!(m.chain_fit(&m.guides[&guide], &made.iter().copied().collect()).unwrap().inside > 0.999);
            if settings.ridge == 1. {
                // Two straight halves and a mitre: six corners, seen from either face.
                let expanded = m.expand_entities(&BTreeSet::from([timber]));
                assert_eq!(expanded.iter().filter(|id| m.faces.contains_key(id)).count(), 8);
            }
            m.validate().unwrap();
        }
    }

    #[test]
    fn two_blades_meet_plumb_at_the_crown() {
        let (mut m, guide, _) = frame(0., ChainSettings { ridge: 0.25, ..Default::default() });
        let made = m.add_chain_timber(guide, DVec3::X * -A, DVec3::Z * H, 0.2, 0.15, true).unwrap();
        assert_eq!(made.len(), 2);
        let (shared, distance) = contact(&m, made[0], made[1]);
        assert!(shared < 1e-9 && distance < 1e-6, "{shared} {distance}");
        assert!((m.solid_volume(made[0]).unwrap() - m.solid_volume(made[1]).unwrap()).abs() < 1e-9);
        let grain = m.objects[&made[0]].grain_axis.unwrap();
        assert!(grain.dot(DVec3::new(A, 0., H).normalize()).abs() > 0.99, "{grain}");
    }

    #[test]
    fn curved_timbers_that_cannot_be_are_refused() {
        let (mut m, guide, _) = frame(0., Default::default());
        let before = m.clone();
        assert!(m.add_chain_timber(guide, DVec3::X * A, DVec3::X * A, 0.2, 0.15, true).is_err());
        assert!(m.add_chain_timber(guide, DVec3::X * -A, DVec3::X * A, 4., 0.15, true).is_err());
        assert!(m.add_chain_timber(guide, DVec3::X * -A, DVec3::X * A, 0.2, 0., true).is_err());
        assert_eq!(m, before);
        // The curve is smooth enough to be drawn without facets.
        let rings = m.chain_timber_outlines(guide, DVec3::X * -A, DVec3::X * A, 0.2, false).unwrap();
        let upper = &rings[0][..rings[0].len() / 2];
        assert!(upper.windows(3).all(|p| (p[1] - p[0]).angle_between(p[2] - p[1]).to_degrees() < 20.));
    }

    #[test]
    fn a_tilted_chain_makes_no_mirror_image() {
        let mut m = Model::default();
        let guide = m.add_chain(DVec3::ZERO, DVec3::new(4., 0., 1.), 2., Default::default()).unwrap();
        let points = m.guides[&guide].points();
        assert_eq!(m.add_chain_timber(guide, points[20], points[150], 0.2, 0.15, true).unwrap().len(), 1);
    }
}
