//! Cross sections shared by the library, previews and edge machining.
//! Coordinates are metres inward from the rim and down from the picked face.
use super::{Profile, Settings};
use crate::DVec2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bit {
    /// Empty for a localized factory set. Personal copies retain the user's name.
    pub name: String,
    pub pattern: Pattern,
    pub stock: f64,
    pub clearance: f64,
    pub cope: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Pattern {
    Shaker,
    Ogee,
    Drawn(Vec<Node>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub depth: f64,
    pub height: f64,
    /// Horizontal displacement at the midpoint of the incoming quadratic arc.
    pub bend: f64,
}

impl Node {
    pub fn new(depth: f64, height: f64) -> Self {
        Self {
            depth,
            height,
            bend: 0.,
        }
    }

    /// Include the endpoint exactly so a shoulder adjoining an arc is watertight.
    pub fn segment_to(self, end: Self) -> impl Iterator<Item = DVec2> {
        let steps = if end.bend == 0. { 1 } else { 16 };
        (1..=steps).map(move |i| {
            if i == steps {
                return DVec2::new(end.depth, end.height);
            }
            let t = i as f64 / steps as f64;
            DVec2::new(
                self.depth + t * (end.depth - self.depth) + 4. * t * (1. - t) * end.bend,
                self.height + t * (end.height - self.height),
            )
        })
    }
}

impl Bit {
    pub fn paired(&self) -> bool {
        !matches!(self.pattern, Pattern::Drawn(_))
    }

    pub fn title(&self) -> &str {
        if !self.name.is_empty() {
            return &self.name;
        }
        match self.pattern {
            Pattern::Shaker => tr!("bits.shaker"),
            Pattern::Ogee => tr!("bits.ogee"),
            Pattern::Drawn(_) => tr!("bits.custom"),
        }
    }
}

impl Settings {
    pub fn matched_bit(pattern: Pattern) -> Self {
        Self {
            profile: Profile::Library,
            width: 0.00635,
            offset: 0.00635,
            depth: 0.009525,
            bit: Some(
                Bit {
                    pattern,
                    name: String::new(),
                    stock: 0.01905,
                    clearance: 0.,
                    cope: false,
                }
                .into(),
            ),
            ..Self::default()
        }
    }

    pub fn title(&self) -> String {
        let Some(bit) = self.bit.as_deref() else {
            return self.profile.label().into();
        };
        if bit.paired() {
            let pass = if bit.cope {
                tr!("bits.cope")
            } else {
                tr!("bits.stick")
            };
            format!("{} · {pass}", bit.title())
        } else {
            bit.title().into()
        }
    }

    /// Full contour including unmachined lands. A cope removes the complement
    /// of the stick, with half of the requested clearance on either cheek.
    pub fn bit_contour(&self, stock: f64) -> Result<Vec<DVec2>, &'static str> {
        let invalid = tr!("router.invalid_settings");
        let fit = tr!("router.profile_does_not_fit");
        let bit = self.bit.as_deref().ok_or(invalid)?;
        if !Self::SIZE.contains(&stock)
            || !Self::SIZE.contains(&bit.stock)
            || bit.name.chars().count() > 55
            || !bit.clearance.is_finite()
        {
            return Err(invalid);
        }
        let p = DVec2::new;
        let d = self.depth;
        let mut points = vec![];
        match &bit.pattern {
            Pattern::Drawn(nodes) => {
                if !(2..=64).contains(&nodes.len())
                    || bit.cope
                    || nodes[0].height != 0.
                    || nodes[0].bend != 0.
                    || nodes.last() != Some(&Node::new(0., bit.stock))
                {
                    return Err(invalid);
                }
                points.push(p(nodes[0].depth, 0.));
                for (i, pair) in nodes.windows(2).enumerate() {
                    let [a, mut b] = [pair[0], pair[1]];
                    // Only an uncut land can shorten on thinner stock. Keep
                    // a sloped terminal cut at its drawn height on thicker stock.
                    if i + 2 == nodes.len() && a.depth == 0. {
                        b.height = stock;
                    }
                    if b.bend != 0. && b.height == a.height {
                        return Err(tr!("bits.order"));
                    }
                    points.extend(a.segment_to(b));
                }
                points.push(p(0., stock));
            }
            Pattern::Shaker | Pattern::Ogee => {
                let (w, o, c) = (self.width, self.offset, bit.clearance);
                if !Self::SIZE.contains(&d)
                    || !Self::SIZE.contains(&w)
                    || !Self::SIZE.contains(&o)
                    || o + w >= stock
                    || o + w >= bit.stock
                {
                    return Err(tr!("bits.fit"));
                }
                if c < 0. || w - c < 0.0001 {
                    return Err(tr!("bits.clearance_error"));
                }
                if bit.pattern == Pattern::Shaker {
                    let bevel = d * 15_f64.to_radians().tan();
                    if bevel + 0.0001 > o {
                        return Err(tr!("bits.fit"));
                    }
                    points.extend([p(d, 0.), p(0., bevel)]);
                } else {
                    let height = (o * 0.84).min(0.005);
                    for i in 0..=24 {
                        let t = i as f64 / 24.;
                        let x = if t < 0.5 {
                            0.5 + 0.5 * (1. - 4. * t * t).sqrt()
                        } else {
                            0.5 - 0.5 * (1. - 4. * (1. - t).powi(2)).sqrt()
                        };
                        points.push(p(d * x, height * t));
                    }
                }
                let allowance = if bit.cope { c / 2. } else { 0. };
                let (a, b) = (o + allowance, o + w - allowance);
                points.extend([p(0., a), p(d, a), p(d, b), p(0., b), p(0., stock)]);
                if bit.cope {
                    for point in &mut points {
                        point.x = d - point.x;
                    }
                }
            }
        }
        points.dedup();
        if points.iter().any(|v| {
            !v.is_finite() || !(0. ..=100.).contains(&v.x) || !(0. ..=stock).contains(&v.y)
        }) || points.windows(2).any(|ab| ab[0].y > ab[1].y)
            || points.windows(3).any(|abc| {
                abc[0].y == abc[2].y && (abc[1].x - abc[0].x) * (abc[2].x - abc[1].x) < 0.
            })
        {
            return Err(tr!("bits.order"));
        }
        if !points
            .windows(2)
            .any(|ab| ab[1].y > ab[0].y && ab[0].x.max(ab[1].x) >= 0.0001)
        {
            return Err(fit);
        }
        if self.reverse {
            points.reverse();
            for point in &mut points {
                point.y = stock - point.y;
            }
        }
        Ok(points)
    }
}
