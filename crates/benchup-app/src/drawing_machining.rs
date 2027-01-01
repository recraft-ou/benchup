//! Paper-space machining notes from the source features of an isolated part.
use super::*;
use benchup_core::{
    UnitSettings,
    joinery::{JoineryOptions, JointKind, JointSettings},
    router::{Profile, Settings},
};

const INK: Color32 = Color32::from_rgb(35, 55, 62);

#[derive(Default)]
pub(in crate::app) struct MachiningNotes {
    joints: Vec<Note>,
    routes: Vec<Note>,
    holes: Vec<Note>,
}

struct Note {
    target: DrawingTarget,
    label: String,
    location: Option<FeatureLocation>,
    route_path: Option<[DVec3; 2]>,
    show_shoulder: bool,
}

struct FeatureLocation {
    anchor: DVec3,
    surface_normal: Option<DVec3>,
}

impl MachiningNotes {
    pub(super) fn for_sheet(
        model: &Model,
        drawn: &Model,
        sheet: &DrawingSheet,
        units: UnitSettings,
        errors: &[(u64, String)],
    ) -> Self {
        let Some(id) = sheet
            .object
            .filter(|_| !sheet.exploded && (sheet.machining.joinery || sheet.machining.shaping))
        else {
            return Self::default();
        };
        let entities = model.expand_entities(&BTreeSet::from([id]));
        let errors: BTreeMap<_, _> = errors
            .iter()
            .map(|(id, error)| (*id, error.as_str()))
            .collect();
        let mut notes = Self::default();
        if sheet.machining.joinery {
            for (&id, connection) in &model.connections {
                let ConnectionOperation::Joinery(settings) = &connection.operation else {
                    continue;
                };
                let included = connection
                    .members
                    .map(|id| entities.contains(&id) && !model.is_hidden(id));
                if !included.contains(&true) {
                    continue;
                }
                let [first, second] = connection.members.map(|id| model.objects.get(&id));
                let (Some(first), Some(second)) = (first, second) else {
                    continue;
                };
                let mut location = None;
                let detail = match errors.get(&id) {
                    Some(error) => (*error).to_owned(),
                    None => match model.prepare_joinery(connection.members) {
                        Ok(stock) if settings.valid() => {
                            location = Some(joint_location(stock, settings, !included[0]));
                            joint_dimensions(stock, settings, units, !included[0])
                        }
                        Ok(_) => {
                            tr!("core.joinery.invalid_wood_joint_settings_or_pair_of_boards").into()
                        }
                        Err(error) => error.into(),
                    },
                };
                notes.joints.push(Note {
                    target: DrawingTarget::Joint(id),
                    label: format!(
                        "{} · {} / {}\n{detail}",
                        match (settings.kind, included) {
                            (JointKind::MortiseTenon, [true, false]) => tr!("drawings.tenon"),
                            (JointKind::MortiseTenon, [false, true]) => tr!("drawings.mortise"),
                            _ => settings.kind.label(),
                        },
                        first.name,
                        second.name,
                    ),
                    location,
                    route_path: None,
                    show_shoulder: included[0] && settings.kind == JointKind::MortiseTenon,
                });
            }
        }
        if sheet.machining.shaping {
            for (&id, settings) in &model.routes {
                if settings.profile == Profile::None
                    || !entities.contains(&id)
                    || model.is_hidden(id)
                {
                    continue;
                }
                let Some(edge) = model.edges.get(&id) else {
                    continue;
                };
                let name = model
                    .route_board(id)
                    .and_then(|id| model.objects.get(&id))
                    .map_or_else(
                        || settings.title(),
                        |board| format!("{} · {}", settings.title(), board.name),
                    );
                let values = errors.get(&id).map_or_else(
                    || route_dimensions(settings, model.route_on_surface(id), units),
                    |error| (*error).to_owned(),
                );
                let location = (!errors.contains_key(&id)).then(|| {
                    let (a, b) = model.points(edge);
                    route_location(drawn, id, (a + b) * 0.5)
                });
                let length_label = tr!("app.length");
                let length = units.format_length(model.edge_length(edge));
                notes.routes.push(Note {
                    target: DrawingTarget::Route(id),
                    label: format!("{name} · {length_label} {length}\n{values}"),
                    route_path: location.as_ref().map(|_| {
                        let (a, b) = model.points(edge);
                        [a, b]
                    }),
                    location,
                    show_shoulder: false,
                });
            }
        }
        notes
    }

    pub(super) fn transform(&mut self, frame: &super::layout::PartFrame, units: UnitSettings) {
        for note in self.joints.iter_mut().chain(&mut self.routes) {
            let Some(location) = &mut note.location else { continue };
            location.anchor = frame.point(location.anchor);
            location.surface_normal = location.surface_normal.map(|n| frame.vector(n));
            if let Some([start, end]) = note.route_path {
                let location = tr!("drawings.route_endpoints",
                    start = xyz(frame.point(start), units), end = xyz(frame.point(end), units));
                note.label.push_str(&format!("\n{location}"));
            } else if let Some(normal) = location.surface_normal {
                let coordinates = reference_location(location.anchor, normal, units);
                note.label.push_str(&format!("\n{coordinates}"));
                if note.show_shoulder {
                    let axis = normal.abs().max_position();
                    let position = coordinate(axis, location.anchor[axis], units);
                    note.label.push_str(&format!("\n{}", tr!("drawings.joint_shoulder", location = position)));
                }
            } else {
                note.label.push_str(&format!("\n{}", tr!("drawings.verify_location")));
            }
        }
    }

    pub(super) fn add_bores(
        &mut self, bores: &super::layout::Bores, blank: DVec3, units: UnitSettings,
    ) {
        for (&id, bore) in bores {
            let axis = bore.normal.abs().max_position();
            // The stock envelope disambiguates reversed entry face winding.
            let normal = if bore.normal[axis].abs() >= 1. - 1e-6 {
                DVec3::AXES[axis] * if bore.center[axis] > blank[axis] * 0.5 { 1. } else { -1. }
            } else {
                bore.normal
            };
            let diameter = units.format_length(bore.settings.diameter);
            let depth = bore.settings.depth.map_or_else(
                || tr!("drawings.through").to_owned(),
                |depth| tr!("drawings.blind_depth", depth = units.format_length(depth)),
            );
            let label = tr!("drawings.bore_size", diameter = diameter, depth = depth);
            let coordinates = reference_location(bore.center, normal, units);
            self.holes.push(Note {
                target: DrawingTarget::Bore(id),
                label: format!("{label}\n{coordinates}"),
                route_path: None,
                show_shoulder: false,
                location: Some(FeatureLocation { anchor: bore.center, surface_normal: Some(normal) }),
            });
        }
    }

    fn columns(&self) -> impl Iterator<Item = (&'static str, &[Note], usize)> {
        [
            (tr!("app.main_section.joinery"), self.joints.as_slice(), 0),
            (tr!("app.main_section.shaping"), self.routes.as_slice(), self.joints.len()),
            (tr!("drawings.hole_schedule"), self.holes.as_slice(), self.joints.len() + self.routes.len()),
        ].into_iter().filter(|(_, notes, _)| !notes.is_empty())
    }

    pub(super) fn schedule(&self) -> impl Iterator<Item=String> + '_ {
        self.columns().flat_map(|(heading,notes,offset)| {
            notes.iter().enumerate().map(move |(i,note)| format!("{}. {} · {}",offset+i+1,heading,note.label))
        })
    }

    pub(super) fn locations(&self) -> impl Iterator<Item=(DrawingTarget,usize,DVec3,Option<DVec3>)> + '_ {
        self.joints.iter().chain(&self.routes).chain(&self.holes).enumerate().filter_map(|(i,note)| {
            let feature = note.location.as_ref()?;
            Some((note.target,i+1,feature.anchor,feature.surface_normal))
        })
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = String> + '_ {
        self.columns().flat_map(|(_, notes, offset)| notes.iter().enumerate()
            .map(move |(index, note)| format!("{}. {}", offset + index + 1, note.label)))
    }

    pub(in crate::app) fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.routes.is_empty() && self.holes.is_empty()
    }

    pub(super) fn preferred_height(&self) -> f32 {
        let height = |rows: &[Note]| {
            rows.iter().map(|note| (note.label.lines().count() as f32 * 16.).max(25.) + 4.)
                .sum::<f32>()
        };
        40. + self.columns().map(|(_, notes, _)| height(notes)).fold(0., f32::max)
    }

    /// Lay out small paper-space indicators once per capture, using a view
    /// that faces the cut when possible. The legend uses the same row numbers.
    pub(in crate::app) fn paint_indicators(
        &self,
        ui: &egui::Ui,
        scene: Rect,
        camera: &Camera,
        area: Rect,
        later_view_directions: &[DVec3],
        previous: &BTreeSet<usize>,
        mut occupied: Vec<Rect>,
    ) -> Vec<usize> {
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        let facing = camera.right().cross(camera.up());
        let mut painted = Vec::new();
        let mut indicators = Vec::new();
        for (index, note) in self.joints.iter().chain(&self.routes).chain(&self.holes).enumerate() {
            let number = index + 1;
            let Some(location) = &note.location else {
                continue;
            };
            if previous.contains(&number) {
                continue;
            }
            if location.surface_normal.is_some_and(|normal| {
                let alignment = normal.dot(facing);
                later_view_directions
                    .iter()
                    .any(|dir| normal.dot(*dir) > alignment + 0.1)
            }) {
                continue;
            }
            let Some(pixel) = camera.project(location.anchor, dv(scene.size())) else {
                continue;
            };
            let anchor = scene.min + pv(pixel);
            if !scene.expand(1.).contains(anchor) || !area.contains(anchor) {
                continue;
            }
            let galley = number_label(&painter, number);
            let size = Vec2::splat(indicator_diameter(galley.size()));
            let Some(bounds) = place_indicator(anchor, size, area, &occupied) else {
                continue;
            };
            painter.line_segment(
                [anchor, bounds.center()],
                Stroke::new(0.9, INDICATOR_INK.gamma_multiply(0.7)),
            );
            painter.circle_filled(anchor, 1.8, INDICATOR_INK);
            indicators.push((bounds, galley));
            occupied.push(bounds);
            painted.push(number);
        }
        for (bounds, galley) in indicators {
            paint_number(&painter, bounds.center(), bounds.width(), galley);
        }
        painted
    }

    pub(in crate::app) fn paint(&self, ui: &egui::Ui, rect: Rect) -> bool {
        let margin = 16.;
        let count = self.columns().count().max(1) as f32;
        let width = (rect.width() - (count + 1.) * margin) / count;
        ui.painter().hline(
            rect.shrink(margin).x_range(),
            rect.top() + 2.,
            Stroke::new(0.75, INK),
        );
        let mut overflow = false;
        let mut x = rect.left() + margin;
        for (heading, rows, offset) in self.columns() {
            let column = Rect::from_min_max(
                egui::pos2(x, rect.top() + 10.),
                egui::pos2(x + width, rect.bottom() - 8.),
            );
            let painter = ui
                .painter()
                .with_clip_rect(column.intersect(ui.clip_rect()));
            painter.text(
                column.min,
                Align2::LEFT_TOP,
                heading,
                FontId::proportional(14.),
                INK,
            );
            let font = FontId::proportional(12.);
            let mut y = column.top() + 22.;
            let gutter = indicator_diameter(number_label(&painter, offset + rows.len()).size());
            let text_left = x + 3. + gutter + 6.;
            for (index, row) in rows.iter().enumerate() {
                let galley = painter.layout(
                    row.label.clone(),
                    font.clone(),
                    INK,
                    column.right() - text_left,
                );
                let height = galley.size().y.max(gutter);
                let reserve = if index + 1 < rows.len() { 20. } else { 0. };
                if y + height + reserve > column.bottom() {
                    painter.text(egui::pos2(x, y), Align2::LEFT_TOP, "…", font, INK);
                    overflow = true;
                    break;
                }
                let number = number_label(&painter, offset + index + 1);
                let diameter = indicator_diameter(number.size());
                let center = egui::pos2(x + 3. + gutter * 0.5, y + height * 0.5);
                paint_number(&painter, center, diameter, number);
                let top = y + (height - galley.size().y) * 0.5;
                painter.galley(egui::pos2(text_left, top), galley, INK);
                y += height + 4.;
            }
            x += width + margin;
        }
        overflow
    }
}

fn number_label(painter: &egui::Painter, number: usize) -> Arc<egui::Galley> {
    painter.layout_no_wrap(number.to_string(), FontId::proportional(12.), INDICATOR_INK)
}

fn indicator_diameter(size: Vec2) -> f32 {
    (size.x + 8.).max(20.)
}

fn paint_number(painter: &egui::Painter, center: Pos2, diameter: f32, label: Arc<egui::Galley>) {
    painter.circle(
        center,
        diameter * 0.5,
        Color32::WHITE,
        Stroke::new(0.9, INDICATOR_INK),
    );
    painter.galley(center - label.size() * 0.5, label, INDICATOR_INK);
}

fn place_indicator(anchor: Pos2, size: Vec2, area: Rect, occupied: &[Rect]) -> Option<Rect> {
    if size.x > area.width() || size.y > area.height() {
        return None;
    }
    let half = size * 0.5;
    let centers = area.shrink2(half);
    let outward = anchor - area.center();
    let direction = outward.y.atan2(outward.x);
    for distance in [14., 26., 42., 62., 88.] {
        for step in [0., 1., -1., 2., -2., 3., -3., 4.] {
            let dir = Vec2::angled(direction + step * std::f32::consts::FRAC_PI_4);
            let center = centers.clamp(anchor + dir * (half.x + distance));
            let bounds = Rect::from_center_size(center, size);
            if !bounds.expand(7.).contains(anchor)
                && occupied
                    .iter()
                    .all(|other| !other.intersects(bounds.expand(4.)))
            {
                return Some(bounds);
            }
        }
    }
    None
}

fn route_location(drawn: &Model, edge: u64, midpoint: DVec3) -> FeatureLocation {
    // A routed corner can leave the original edge in empty space. Prefer the
    // nearest part of its rendered cut surface for the leader endpoint.
    let appearance = &drawn.routing_appearance;
    let (anchor, surface_normal) = appearance
        .by_source
        .get(&edge)
        .into_iter()
        .flatten()
        .filter(|id| appearance.faces.contains(id))
        .filter_map(|id| drawn.faces.get(id))
        .flat_map(|face| drawn.face_triangles(face))
        .map(|[a, b, c]| ((a + b + c) / 3., (b - a).cross(c - a).try_normalize()))
        .min_by(|(a, _), (b, _)| {
            a.distance_squared(midpoint)
                .total_cmp(&b.distance_squared(midpoint))
        })
        .unwrap_or((midpoint, None));
    FeatureLocation {
        anchor,
        surface_normal,
    }
}

fn joint_location(
    stock: JoineryOptions,
    settings: &JointSettings,
    receiver: bool,
) -> FeatureLocation {
    let overlap = stock.overlap();
    let (lo, hi) = overlap.bounds;
    let mut anchor = (lo + hi) * 0.5;
    let mut surface_normal = None;
    if matches!(settings.kind, JointKind::MortiseTenon | JointKind::Rabbet) {
        let (depth, width) = (settings.depth_axis, settings.width_axis);
        let across = 3 - depth - width;
        let forward = stock.forward(depth);
        anchor[depth] = if forward { lo[depth] } else { hi[depth] };
        if settings.kind == JointKind::MortiseTenon {
            let thickness = (hi[across] - lo[across]) * settings.height_ratio;
            anchor[across] = lo[across]
                + (hi[across] - lo[across] - thickness) * settings.shoulder_balance
                + thickness * 0.5;
        } else {
            anchor[width] = lo[width] + (hi[width] - lo[width]) * settings.width_ratio * 0.5;
        }
        let mut normal = DVec3::ZERO;
        normal[depth] = if forward != receiver { 1. } else { -1. };
        surface_normal = Some(overlap.frame.world(normal));
    }
    FeatureLocation {
        anchor: overlap.frame.world(anchor),
        surface_normal,
    }
}

fn coordinate(axis: usize, value: f64, units: UnitSettings) -> String {
    let value = if value.abs() <= benchup_core::document::EPS { 0. } else { value };
    format!("{} {}", ["X", "Y", "Z"][axis], units.format_length(value))
}

fn xyz(point: DVec3, units: UnitSettings) -> String {
    (0..3).map(|axis| coordinate(axis, point[axis], units)).collect::<Vec<_>>().join(" · ")
}

fn reference_location(point: DVec3, normal: DVec3, units: UnitSettings) -> String {
    let axis = normal.abs().max_position();
    if normal[axis].abs() < 1. - 1e-6 {
        return tr!("drawings.verify_location").into();
    }
    let axes = ["X", "Y", "Z"];
    let face = format!("{}{}", axes[axis], if normal[axis] > 0. { "+" } else { "−" });
    let offsets = (0..3).filter(|&i| i != axis)
        .map(|i| coordinate(i, point[i], units))
        .collect::<Vec<_>>().join(" · ");
    tr!("drawings.reference_location", face = face, offsets = offsets)
}

fn length_fields(units: UnitSettings, fields: &[(&str, f64)]) -> Vec<String> {
    fields
        .iter()
        .map(|(label, value)| format!("{label} {}", units.format_workshop_length(*value)))
        .collect()
}

fn route_dimensions(settings: &Settings, surface: bool, units: UnitSettings) -> String {
    if let Some(bit) = &settings.bit {
        let mut fields = vec![(tr!("router.depth"),settings.depth)];
        if bit.paired() {
            fields.extend([(tr!("router.width"),settings.width),(tr!("router.offset"),settings.offset),(tr!("bits.clearance"),bit.clearance)]);
        }
        return length_fields(units, &fields).join(" · ");
    }
    let width = crate::app::router::profile_width_label(settings.profile, surface);
    let mut fields = vec![(width, settings.width)];
    if surface && settings.profile == Profile::Bevel {
        fields.push((
            tr!("router.depth"),
            settings.width * 0.5 * settings.angle_degrees.to_radians().tan(),
        ));
    } else if surface || matches!(settings.profile, Profile::Groove | Profile::Rabbet) {
        fields.push((tr!("router.depth"), settings.depth));
    }
    match settings.profile {
        Profile::Groove if !surface => fields.push((tr!("router.offset"), settings.offset)),
        Profile::Bead => fields.push((tr!("router.shoulder"), settings.offset)),
        _ => {}
    }
    let mut values = length_fields(units, &fields);
    if settings.profile == Profile::Bevel {
        values.push(format!(
            "{} {}",
            tr!("router.angle"),
            units.format_angle(settings.angle_degrees)
        ));
    }
    if settings.reverse
        && !surface
        && matches!(
            settings.profile,
            Profile::Bevel | Profile::Groove | Profile::Rabbet
        )
    {
        values.push(tr!("router.reverse").into());
    }
    values.join(" · ")
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt;
    use benchup_core::connections::Connection;

    #[test]
    fn drawing_views_show_only_numbers_and_match_the_legend() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(560., 280.));
        let scene = rect.shrink(38.);
        let points = [DVec3::ZERO, DVec3::new(0.3, 0.1, 0.04)];
        let size = [scene.width() as u32, scene.height() as u32];
        let top = screenshots::fitted_camera(&points, &Camera::default(), 1, size);
        let right = screenshots::fitted_camera(&points, &Camera::default(), 5, size);
        let notes = MachiningNotes {
            holes: Vec::new(),
            joints: vec![Note {
                target: DrawingTarget::Joint(1),
                route_path: None, show_shoulder: false,
                label: "Mortise and tenon\nWidth 10 mm".into(),
                location: Some(FeatureLocation {
                    anchor: DVec3::new(0.3, 0.06, 0.02),
                    surface_normal: Some(DVec3::X),
                }),
            }],
            routes: vec![Note {
                target: DrawingTarget::Route(1),
                route_path: None, show_shoulder: false,
                label: "Roundover\nRadius 5 mm".into(),
                location: Some(FeatureLocation {
                    anchor: DVec3::new(0.23, 0.04, 0.),
                    surface_normal: None,
                }),
            }],
        };
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };
        let labels = |output: egui::FullOutput| {
            output
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut previous = BTreeSet::new();
        let output = ctx.run_test_ui(input(), |ui| {
            let painted =
                notes.paint_indicators(ui, scene, &top, rect, &[DVec3::X], &previous, Vec::new());
            previous.extend(painted);
        });
        assert_eq!(labels(output), ["2"]);
        let output = ctx.run_test_ui(input(), |ui| {
            let painted =
                notes.paint_indicators(ui, scene, &right, rect, &[], &previous, Vec::new());
            previous.extend(painted);
        });
        assert_eq!(labels(output), ["1"]);
        assert_eq!(previous, BTreeSet::from([1, 2]));
        let output = ctx.run_test_ui(input(), |ui| { notes.paint(ui, rect); });
        let legend = labels(output);
        assert!(
            legend
                .windows(2)
                .any(|labels| labels == ["1", "Mortise and tenon\nWidth 10 mm"])
        );
        assert!(
            legend
                .windows(2)
                .any(|labels| labels == ["2", "Roundover\nRadius 5 mm"])
        );
    }

    #[test]
    fn object_sheets_apply_and_dimension_each_selected_operation() {
        let mut blank = Model::default();
        let corners = [
            DVec3::ZERO,
            DVec3::X * 0.3,
            DVec3::new(0.3, 0.1, 0.),
            DVec3::Y * 0.1,
            DVec3::ZERO,
        ];
        blank.draw_polyline(&corners, false).unwrap();
        let face = *blank.faces.keys().next().unwrap();
        let normal = benchup_core::faces::plane(&blank, &blank.faces[&face].vertices)
            .unwrap()
            .normal;
        blank.push_pull(face, 0.04 / normal.z).unwrap();
        let mut stock = Model::default();
        let a = stock.paste_entities(&blank, DVec3::ZERO);
        let a = stock.make_object(&a, false, "Tenon").unwrap();
        let b = stock.paste_entities(&blank, DVec3::X * 0.25);
        let b = stock.make_object(&b, false, "Mortise").unwrap();
        let joint = JointSettings::default();
        stock
            .add_connection(Connection {
                members: [a, b],
                entry_face: None,
                operation: ConnectionOperation::Joinery(joint.clone()),
            })
            .unwrap();
        let edge = stock.objects[&a]
            .entities
            .iter()
            .copied()
            .find(|id| {
                stock.edges.get(id).is_some_and(|edge| {
                    let (start, end) = stock.points(edge);
                    [start, end].into_iter().all(|p| p.x == 0. && p.z == 0.)
                })
            })
            .unwrap();
        let route = Settings::default();
        stock.routes.insert(edge, route.clone());
        let scene = Scene::new("Project".into(), Default::default(), stock.clone());
        let units = UnitSettings {
            length: benchup_core::LengthUnit::Millimeters,
            ..Default::default()
        };
        let mut set = DrawingSet::default();
        set.sheets.push(serde_json::from_value(serde_json::json!({"object": a})).unwrap());
        assert!(set.sheets[0].machining.joinery && set.sheets[0].machining.shaping);
        for (joinery, shaping) in [(false, false), (true, false), (false, true), (true, true)] {
            set.sheets[0].machining = DrawingMachining { joinery, shaping };
            let (model, errors) = scene.geometry.model_for(&set.sheets[0]);
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(
                model.objects[&b].entities != stock.objects[&b].entities,
                joinery
            );
            let (document, details) = scene.capture_sheet(&set, 0, units).unwrap();
            assert_eq!(document.model.objects.len(), 1);
            assert!(!document.model.has_machining());
            assert_eq!(!document.model.routing_appearance.faces.is_empty(), shaping);
            assert_eq!(details.machining.joints.len(), usize::from(joinery));
            assert_eq!(details.machining.routes.len(), usize::from(shaping));
            if joinery {
                let overlap = stock.prepare_joinery([a, b]).unwrap().overlap().bounds;
                let length = units.format_length((overlap.1 - overlap.0)[joint.depth_axis]);
                let note = &details.machining.joints[0];
                assert!(note.location.is_some());
                assert!(note.label.contains("X+"));
                assert!(note.label.contains(&tr!("drawings.joint_shoulder", location = "X 250.000 mm")));
                assert!(
                    note.label
                        .contains(&format!("{} {length}", tr!("app.length")))
                );
            }
            if shaping {
                let note = &details.machining.routes[0];
                assert!(note.location.is_some());
                assert!(note.label.contains(&units.format_length(route.width)));
            }
        }
        set.sheets[0] = DrawingSheet {
            object: Some(b),
            ..Default::default()
        };
        let (_, details) = scene.capture_sheet(&set, 0, units).unwrap();
        assert_eq!(details.machining.joints.len(), 1);
        assert!(details.machining.joints[0].label.contains("X−"));
        assert!(details.machining.joints[0].label.starts_with(tr!("drawings.mortise")));
        assert!(details.machining.joints[0].label.contains(tr!("joinery.depth")));
        assert!(details.machining.routes.is_empty());
        assert_eq!(*scene.geometry.stock, stock);
    }

    #[test]
    fn screw_notes_give_every_measurement_needed_to_mark_the_holes() {
        let mut model = Model::default();
        let mut board = |lo: DVec3, size: DVec3| {
            let mut body = Model::default();
            let corners = [lo, lo + DVec3::X * size.x, lo + size.with_z(0.), lo + DVec3::Y * size.y, lo];
            body.draw_polyline(&corners, false).unwrap();
            let face = *body.faces.keys().next().unwrap();
            let normal = benchup_core::faces::plane(&body, &body.faces[&face].vertices).unwrap().normal;
            body.push_pull(face, size.z / normal.z).unwrap();
            let ids = model.paste_entities(&body, DVec3::ZERO);
            model.make_object(&ids, false, "Board").unwrap()
        };
        let side = board(DVec3::ZERO, DVec3::new(0.018, 0.3, 0.8));
        let shelf = board(DVec3::new(0.018, 0., 0.4), DVec3::new(0.38, 0.3, 0.018));
        let stock = model.prepare_joinery([side, shelf]).unwrap();
        let units = UnitSettings { length: benchup_core::LengthUnit::Millimeters, ..Default::default() };
        let mut settings = JointSettings {
            kind: JointKind::Screw, depth_axis: 0, width_axis: 1, pocket_count: 3, ..Default::default()
        };
        let label = joint_dimensions(stock, &settings, units, false);
        for (name, value) in [
            (tr!("joinery.diameter"), 0.004),
            (tr!("joinery.screw_length"), 0.05),
            (tr!("joinery.screw_head"), 0.008),
            (tr!("joinery.screw_end_distance"), 0.04),
            (tr!("joinery.screw_spacing"), 0.11),
        ] {
            let expected = format!("{name} {}", units.format_length(value));
            assert!(label.contains(&expected), "{expected}: {label}");
        }
        assert!(label.contains(&format!("{} 3", tr!("joinery.screw_count"))), "{label}");
        // One screw sits in the middle, so there is no spacing to give.
        settings.pocket_count = 1;
        let label = joint_dimensions(stock, &settings, units, false);
        assert!(!label.contains(tr!("joinery.screw_spacing")), "{label}");
        assert!(!label.contains(tr!("joinery.screw_end_distance")), "{label}");
    }
}

fn joint_dimensions(
    stock: JoineryOptions,
    settings: &JointSettings,
    units: UnitSettings,
    receiver: bool,
) -> String {
    use JointKind::*;
    if !settings.valid() {
        return tr!("core.joinery.invalid_wood_joint_settings_or_pair_of_boards").into();
    }
    let mut dimensions = Vec::new();
    let mut details = Vec::new();
    if settings.kind == Screw {
        dimensions.extend([
            (tr!("joinery.diameter"), settings.pocket_thickness),
            (tr!("joinery.screw_length"), settings.screw_length),
            (tr!("joinery.screw_head"), settings.screw_head),
        ]);
        if let Some(spacing) = stock.screw_spacing(settings) {
            dimensions.push((tr!("joinery.screw_end_distance"), settings.screw_end_distance));
            dimensions.push((tr!("joinery.screw_spacing"), spacing));
        }
        details.push(format!("{} {}", tr!("joinery.screw_count"), settings.pocket_count));
    } else if settings.kind.uses_pockets() {
        let depth_label = if settings.kind == PocketScrew {
            tr!("router.depth")
        } else {
            tr!("joinery.depth_per_board")
        };
        dimensions.push((depth_label, settings.pocket_depth));
        if matches!(settings.kind, Dowel | PocketScrew) {
            dimensions.push((tr!("joinery.diameter"), settings.pocket_thickness));
        } else {
            dimensions.push((tr!("joinery.slot_thickness"), settings.pocket_thickness));
        }
        if matches!(settings.kind, Biscuit | Domino) {
            dimensions.push((tr!("joinery.insert_width"), settings.pocket_width));
        }
        if matches!(settings.kind, Biscuit | Domino | Dowel | PocketScrew) {
            details.push(format!(
                "{} {}",
                tr!("joinery.insert_count"),
                settings.pocket_count
            ));
        }
    } else {
        let overlap = stock.overlap().bounds;
        let span = overlap.1 - overlap.0;
        let (d, u) = (settings.depth_axis, settings.width_axis);
        let v = 3 - d - u;
        let width = tr!("router.width");
        let depth = tr!("router.depth");
        let thickness = tr!("stock_settings.thickness");
        match settings.kind {
            MortiseTenon => {
                let length = settings.tenon_length.unwrap_or(span[d]);
                let allowance = if receiver { 2. * settings.clearance } else { 0. };
                dimensions.extend([
                    (width, span[u] * settings.width_ratio + allowance),
                    (thickness, span[v] * settings.height_ratio + allowance),
                    if receiver { (tr!("joinery.depth"), length + settings.mortise_extra_depth) }
                    else { (tr!("app.length"), length) },
                ]);
                for (enabled, label) in [
                    (settings.mitred, tr!("joinery.mitred")),
                    (settings.haunched, tr!("joinery.haunched")),
                ] {
                    if enabled {
                        details.push(label.into());
                    }
                }
                if settings.pegged {
                    details.push(tr!("joinery.pegged", diameter = units.format_workshop_length(benchup_core::joinery::PEG_DIAMETER)));
                }
            }
            Dovetail => {
                if let Some((count, width)) = settings.dovetail_layout(span[u]) {
                    dimensions.push((tr!("joinery.tail_width"), width));
                    details.push(tr!("joinery.tails_in_the_saved_layout", count = count));
                }
                dimensions.push((
                    tr!("joinery.tail_length"),
                    settings.dovetail_length.unwrap_or(span[d]),
                ));
                details.push(format!(
                    "{} {}",
                    tr!("joinery.dovetail_angle"),
                    units.format_angle(settings.taper_degrees)
                ));
            }
            Finger => {
                dimensions.extend([
                    (width, span[u] / (f64::from(settings.fingers) * 2.)),
                    (depth, span[d]),
                ]);
                details.push(format!(
                    "{} {}",
                    tr!("joinery.fingers_on_first_part"),
                    settings.fingers
                ));
            }
            HalfLap => dimensions.extend([
                (width, span[u]),
                (thickness, span[v] * 0.5),
                (depth, span[d]),
            ]),
            TongueGroove | Rabbet => dimensions.extend([
                (width, span[u] * settings.width_ratio),
                (thickness, span[v]),
                (depth, span[d]),
            ]),
            _ => {}
        }
    }
    if settings.clearance > 0. {
        dimensions.push((
            tr!("joinery.receiver_clearance_per_side"),
            settings.clearance,
        ));
    }
    if settings.trim.member().is_some() {
        details.push(format!(
            "{} · {} · {}",
            tr!("joinery.trim_excess"),
            settings.trim.label(),
            settings.keep_end.label()
        ));
    }
    let mut values = length_fields(units, &dimensions);
    values.extend(details);
    values.join(" · ")
}
