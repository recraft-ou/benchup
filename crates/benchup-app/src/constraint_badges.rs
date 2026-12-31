//! Small Design viewport controls. Only constraint anchors need screen-space
//! layout for pointer hit testing and collision avoidance. Keep their layout
//! across frames and reuse the retained two-edge overlay for hover feedback.
use super::*;

const SIDE: f32 = 24.;
const OFFSET: f32 = 21.;
// Bound interactive UI work independently of the size of the scene. Dense
// overlapping constraints remain available from the project sheet and on zoom.
const MAX_BADGES: usize = 128;

#[derive(Clone, Copy)]
pub(super) enum Symbol {
    Local(Kind),
    Variable,
    Link(RelationKind),
}

impl Symbol {
    fn label(self) -> &'static str {
        match self {
            Self::Local(kind) => kind.label(),
            Self::Variable => tr!("pv.shared_hint"),
            Self::Link(kind) => relation_label(kind),
        }
    }

    pub(super) fn paint(self, p: &egui::Painter, c: Pos2, ink: Color32) {
        let stroke = Stroke::new(1.7, ink);
        let pt = |x, y| c + egui::vec2(x, y);
        let line = |a, b| p.line_segment([a, b], stroke);
        match self {
            Self::Variable => {
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    "fx",
                    FontId::proportional(14.),
                    ink,
                );
            }
            Self::Link(Coincident) => {
                p.circle_stroke(c, 6., stroke);
                p.circle_filled(c, 2.5, ink);
            }
            Self::Link(Parallel) => {
                for x in [-3., 3.] {
                    line(pt(x - 3., 6.), pt(x + 3., -6.));
                }
            }
            Self::Link(Perpendicular) => {
                line(pt(-7., 5.), pt(7., 5.));
                line(pt(0., -7.), pt(0., 5.));
            }
            Self::Local(Kind::EqualSpacing) => {
                for y in [-5., 0., 5.] {
                    line(pt(-6., y), pt(6., y));
                }
            }
            Self::Local(Kind::Direction) => {
                line(pt(-5., 5.), pt(5., -5.));
                line(pt(-1., -5.), pt(5., -5.));
                line(pt(5., -5.), pt(5., 1.));
            }
            Self::Link(Rigid) | Self::Local(Kind::Fixed) => {
                icons::sized_line_icon(p, c, "lock", ink, 16.);
            }
            Self::Link(Distance) => {
                for s in [-1., 1.] {
                    line(pt(-6., s * 6.), pt(6., s * 6.));
                    line(pt(-2.5, s * 1.5), pt(0., s * 4.));
                    line(pt(2.5, s * 1.5), pt(0., s * 4.));
                }
                line(pt(0., -4.), pt(0., 4.));
            }
            Self::Local(_) => icons::sized_line_icon(p, c, "dimension", ink, 16.),
        }
    }
}

#[derive(Clone, Copy)]
struct Badge {
    edge: u64,
    // Always address the relation by its source, including on a shared reference.
    link: Option<(u64, u64)>,
    symbol: Symbol,
    anchor: Pos2,
}

#[derive(PartialEq)]
struct LayoutKey {
    revision: u64,
    face_revision: u64,
    relationships: bool,
    context: Option<u64>,
    camera: Camera,
    viewport: Rect,
    area: Rect,
    compass: Option<Pos2>,
    display: benchup_core::DisplaySettings,
}

#[derive(Default)]
pub(in crate::app) struct Badges {
    key: Option<LayoutKey>,
    items: Vec<Badge>,
    // Computing the center of an assembly traverses its children. Cache it
    // along with point hosts and face centers across camera-only changes.
    positions: std::collections::BTreeMap<u64, (u64, DVec3)>,
    bounds: Vec<Rect>,
    // Relationship endpoints use the same section cuts, occluders and
    // exposed-span search as ordinary badges, without creating more buttons.
    pub(super) anchors: std::collections::BTreeMap<u64, Pos2>,
    // Visible alternatives for branching leaders, in screen order along the
    // projected edge. Never move an endpoint behind an intervening part.
    pub(super) branches: std::collections::BTreeMap<u64, [Pos2; 3]>,
}

impl Badges {
    pub(super) fn area(&self) -> Option<Rect> {
        self.key.as_ref().map(|k| k.area)
    }
    pub(super) fn active_anchor(&self) -> Option<Pos2> {
        self.items.first().map(|b| b.anchor)
    }
    pub(in crate::app) fn obstacles(&self) -> &[Rect] {
        &self.bounds
    }

    fn place(&mut self, key: &LayoutKey, badge: Badge, tangent: Vec2) {
        let area = key.area;
        let side = if key.relationships { 34. } else { SIDE };
        let offset = if key.relationships { 32. } else { OFFSET };
        let mut normal = egui::vec2(-tangent.y, tangent.x);
        if normal.y > 0. || (normal.y == 0. && normal.x > 0.) {
            normal = -normal;
        }
        // Keep the control accessible near the toolbars even when its
        // anchor is at the very end of the visible segment.
        let centers = area.shrink(side * 0.5);
        if centers.is_negative() {
            return;
        }
        // Prefer the same side regardless of the edge's drawing direction.
        let step = side + 4.;
        for slide in [0., step, -step, 2. * step, -2. * step] {
            for sign in [1., -1.] {
                let center = badge.anchor + normal * (sign * offset) + tangent * slide;
                let mut center = centers.clamp(center);
                if let Some(compass) = key.compass {
                    let clearance = COMPASS_RADIUS + side * 0.75;
                    if center.distance(compass) < clearance {
                        // The compass occupies the lower right corner.
                        if compass.x - center.x > compass.y - center.y {
                            center.x = compass.x - clearance;
                        } else {
                            center.y = compass.y - clearance;
                        }
                    }
                }
                if center.distance(badge.anchor) < side * 0.75 {
                    continue;
                }
                let rect = Rect::from_center_size(center, Vec2::splat(side));
                if area.contains_rect(rect)
                    && !self
                        .bounds
                        .iter()
                        .any(|other| other.expand(3.).intersects(rect))
                {
                    self.bounds.push(rect);
                    self.items.push(badge);
                    return;
                }
            }
        }
    }

    fn layout(&mut self, app: &BenchUpApp, key: LayoutKey) {
        if self.key.as_ref().is_none_or(|old| {
            old.revision != key.revision
                || old.face_revision != key.face_revision
                || old.context != key.context
        }) {
            self.positions.clear();
        }
        self.bounds.clear();
        self.items.clear();
        self.anchors.clear();
        self.branches.clear();
        let model = app
            .relationship_preview()
            .map_or(&app.doc.model, AsRef::as_ref);
        let size = dv(key.viewport.size());
        let view = key.camera.view(size);
        let display = &key.display;
        let (faces, entities, picking) = app.badge_occluders();
        let opaque = !display.x_ray && display.face_style != benchup_core::FaceStyle::Wireframe;
        // The controls need CPU hit bounds before drawing. Query the retained
        // face hierarchy for just their anchors, with a fixed budget even when
        // a large assembly has many constraints behind the same panel.
        let mut add =
            |edge: u64, link: Option<(u64, u64)>, symbol: Option<Symbol>, rays_left: &mut usize| {
                if symbol.is_none() && self.anchors.contains_key(&edge) {
                    return None;
                }
                let (entity, (a, b)) = if let Some(e) = model.edges.get(&edge) {
                    (edge, model.points(e))
                } else {
                    let (host, point) = if let Some(&cached) = self.positions.get(&edge) {
                        cached
                    } else {
                        let host = model.relation_entity(edge)?;
                        let point = model.relation_position(edge)?;
                        self.positions.insert(edge, (host, point));
                        (host, point)
                    };
                    (host, (point, point))
                };
                let state = app.entity_cache.get(entity);
                if (state.context.is_none() && symbol.is_some()) || !state.displayed(display) {
                    return None;
                }
                let object = model.objects.contains_key(&edge);
                let (a, b) = display.section_segment(a, b)?;
                let (start, end) = view.segment(a, b)?;
                let delta = end - start;
                // An edge viewed end-on still has a valid screen anchor.
                let length = delta.length();
                let end_on = length < 1.;
                let tangent = if end_on { Vec2::X } else { pv(delta / length) };
                // Try the midpoint first. If a nearer part covers it, move
                // the leader to an exposed stretch of the clipped edge.
                let samples = if end_on {
                    1
                } else if length < f64::from(SIDE) {
                    3
                } else {
                    7
                };
                let mut visible = |pixel| {
                    if !opaque {
                        return true;
                    }
                    if *rays_left == 0 {
                        return false;
                    }
                    *rays_left -= 1;
                    let ray = view.ray(pixel);
                    let point = if end_on {
                        // A ray parallel to an edge has no unique closest
                        // point. Test its near end in either drawing direction.
                        if view.view_distance(a) < view.view_distance(b) {
                            a
                        } else {
                            b
                        }
                    } else {
                        ray.segment_point(a, b)
                    };
                    picking
                        .nearest_unscoped(faces, entities, ray)
                        .is_none_or(|(hit, t, _)| {
                            t + 1e-5 >= point.distance(ray.origin)
                                || object && entities.selected(model, hit, &[edge].into())
                        })
                };
                let anchor = [0.5, 0.25, 0.75, 0.125, 0.875, 0.0625, 0.9375]
                    .into_iter()
                    .take(samples)
                    .map(|t| start + delta * t)
                    .find(|&pixel| visible(pixel))?;
                let anchor = key.viewport.min + pv(anchor);
                self.anchors.insert(edge, anchor);
                let mut badge_anchor = anchor;
                if key.relationships && length >= 96. {
                    let reversed = if delta.x.abs() >= delta.y.abs() {
                        delta.x < 0.
                    } else {
                        delta.y < 0.
                    };
                    let alternatives = [0.167, 0.69, 0.845].map(|t| {
                        let pixel = start + delta * if reversed { 1. - t } else { t };
                        if visible(pixel) {
                            key.viewport.min + pv(pixel)
                        } else {
                            anchor
                        }
                    });
                    self.branches.insert(edge, alternatives);
                    badge_anchor = alternatives[2];
                }
                let symbol = symbol?;
                if let Some(pair) = link
                    && self.items.iter().any(|badge| {
                        badge.link == Some(pair) && badge.anchor.distance(anchor) < SIDE + 4.
                    })
                {
                    return None;
                }
                self.place(
                    &key,
                    Badge {
                        edge,
                        link,
                        symbol,
                        anchor: badge_anchor,
                    },
                    tangent,
                );
                Some(self.bounds.len())
            };
        let mut rays_left = MAX_BADGES * 8;
        if let Some(view) = &app.relationships {
            if view.show_badge() && app.has_constraint(view.root) {
                add(view.root, None, Some(Symbol::Variable), &mut rays_left);
            }
            if display.show_relationships {
                for id in view.endpoints(model) {
                    if rays_left == 0 {
                        break;
                    }
                    add(id, None, None, &mut rays_left);
                }
            }
            self.key = Some(key);
            return;
        }
        let linked = model.relations.iter().flat_map(|(&source, r)| {
            let pair = Some((source, r.reference));
            [source, r.reference]
                .into_iter()
                .chain(r.members())
                .map(move |id| (id, pair, Symbol::Link(r.kind)))
        });
        let local = model.constraints.iter().map(|(&edge, c)| {
            let symbol = if c.variable().is_some() {
                Symbol::Variable
            } else {
                Symbol::Local(Kind::of(c))
            };
            (edge, None, symbol)
        });
        // Fan-in has one entry point per reference edge, regardless of
        // how many followers it has. A local rule keeps its own symbol.
        let mut seen = BTreeSet::new();
        for (edge, link, symbol) in linked.chain(local) {
            if link.is_some() && !seen.insert(edge) {
                continue;
            }
            if add(edge, link, Some(symbol), &mut rays_left) == Some(MAX_BADGES) || rays_left == 0 {
                break;
            }
        }
        self.key = Some(key);
    }
}

impl BenchUpApp {
    // Called after scene painting, which restores the source caches.
    // Use the faces actually drawn, including machined boards and openings.
    fn badge_occluders(
        &self,
    ) -> (
        &renderer::FaceCache,
        &renderer::EntityCache,
        &crate::picking::PickingCache,
    ) {
        if self.uses_evaluated_scene() {
            (
                &self.render_face_cache,
                &self.render_entity_cache,
                &self.render_picking_cache,
            )
        } else {
            (&self.face_cache, &self.entity_cache, &self.picking_cache)
        }
    }

    // Input is dispatched against the badges in the last painted frame.
    pub(in crate::app) fn constraint_badge_at(&self, pos: Pos2) -> bool {
        self.tool == Tool::Select
            && !self.navigating()
            && self.pending_relation.is_none()
            && (self
                .relationships
                .as_ref()
                .is_some_and(|v| v.hit(pos).is_some())
                || self
                    .constraint_badges
                    .bounds
                    .iter()
                    .any(|r| r.contains(pos)))
    }

    pub(in crate::app) fn prepare_constraint_badges(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        top: Rect,
        rail: Option<Rect>,
    ) {
        let model = &self.doc.model;
        if !self.gpu_ready
            || self.main_section != MainSection::Design
            || (!matches!(self.tool, Tool::Select | Tool::Orbit) && !self.navigating())
            || self.pending_relation.is_some()
            || self.history_preview.is_some()
            || self.paste_preview.is_some()
            || self.screenshot.open
            || !self.doc.display.edges
            || (self.relationships.is_none()
                && model.relations.is_empty()
                && model.constraints.is_empty())
        {
            self.constraint_badges = Badges::default();
            return;
        }
        let mut area = rect.shrink(4.);
        area.min.y = area.min.y.max(top.bottom() + 4.);
        if let Some(rail) = rail {
            area.max.y = area.max.y.min(rail.top() - 4.);
        }
        let key = LayoutKey {
            revision: self.document_revision(ui.ctx()),
            relationships: self.relationships.is_some(),
            face_revision: self.badge_occluders().0.revision(),
            context: self.doc.model.edit_context,
            camera: self.doc.camera.clone(),
            viewport: rect,
            area,
            compass: self.compass_center(),
            display: self.doc.display.clone(),
        };
        if self.constraint_badges.key.as_ref() == Some(&key) {
            return;
        }
        // The handle IDs are always source entities, including when
        // machining has replaced an edge in the rendered geometry.
        self.entity_cache
            .update_for_revision(&self.doc.model, key.revision);
        let mut badges = std::mem::take(&mut self.constraint_badges);
        badges.layout(self, key);
        self.constraint_badges = badges;
    }

    pub(in crate::app) fn show_constraint_badges(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        moving: bool,
    ) {
        if self.relationships.is_some() {
            self.paint_relationships(ui, rect, moving);
            return;
        }
        let badges = &self.constraint_badges;
        if badges.items.is_empty() {
            return;
        }
        let p = ui.painter().with_clip_rect(rect);
        let colors = Palette::for_ui(ui);
        let accent = if ui.visuals().dark_mode {
            Color32::from_rgb(135, 192, 255)
        } else {
            Color32::from_rgb(30, 92, 181)
        };
        let interactive = self.tool == Tool::Select && !moving && !self.navigating();
        let mut clicked = None;
        let mut hovered = None;
        for (&badge, &bounds) in badges.items.iter().zip(&badges.bounds) {
            let active = if interactive {
                let response = ui.interact(
                    bounds,
                    ui.scope_id()
                        .with(("constraint_badge", badge.edge, badge.link)),
                    Sense::click(),
                );
                let active = response.hovered() || response.has_focus();
                let hot = response.hovered() || response.is_pointer_button_down_on();
                if hot {
                    hovered = Some(badge);
                }
                if response.clicked() {
                    clicked = Some(badge);
                }
                let label = if badge.link.is_none() {
                    self.doc
                        .model
                        .constraints
                        .get(&badge.edge)
                        .and_then(Constraint::variable)
                        .unwrap_or_else(|| badge.symbol.label())
                } else {
                    badge.symbol.label()
                };
                response
                    .accessible_name(label)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_ui(|ui| {
                        ui.strong(label);
                        if let Some((a, b)) = badge.link {
                            ui.label(format!(
                                "{} ↔ {}",
                                edge_label(&self.doc.model, a),
                                edge_label(&self.doc.model, b)
                            ));
                        } else {
                            ui.label(edge_label(&self.doc.model, badge.edge));
                        }
                    });
                active
            } else {
                false
            };
            let center = bounds.center();
            let stem = (center - badge.anchor).normalized();
            let stroke = if active {
                accent
            } else {
                colors.border.lerp_to_gamma(accent, 0.45)
            };
            p.line_segment([badge.anchor + stem * 2., center], Stroke::new(1.2, stroke));
            p.rect_filled(
                bounds.translate(egui::vec2(0., 1.5)),
                7.,
                Color32::from_black_alpha(28),
            );
            p.rect(
                bounds,
                7.,
                if active { BLUE } else { colors.paper },
                Stroke::new(1., stroke),
                egui::StrokeKind::Inside,
            );
            badge
                .symbol
                .paint(&p, center, if active { Color32::WHITE } else { accent });
        }
        if let Some(badge) = hovered {
            let ids = badge
                .link
                .map_or([Some(badge.edge), None], |(a, b)| [Some(a), Some(b)]);
            let segments = ids.map(|id| {
                let edge = self.doc.model.edges.get(&id?)?;
                if !self.entity_cache.get(edge.id).displayed(&self.doc.display) {
                    return None;
                }
                let (a, b) = self.doc.model.points(edge);
                self.doc.display.section_segment(a, b)
            });
            self.relation_overlay.get_or_insert_default().paint(
                &p,
                rect,
                &self.doc.camera,
                segments,
            );
        }
        if let Some(badge) = clicked {
            self.open_relationships(badge.edge, ui.ctx());
        }
    }
}
