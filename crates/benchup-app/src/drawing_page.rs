//! Composition uses PDF points from the printable body's top left. No DPI,
//! canvas coordinates, grid or selection state enter the page description.
use super::*;
use layout::Ink;
use projection::{Edge, EdgeRuns, Projection};

pub(super) const PT_MM: f32 = 72. / 25.4;

pub(super) fn grid_step(mm: f32) -> f32 {
    mm.clamp(1., 50.) * PT_MM
}

pub(super) fn body_size(settings: &Settings, name: &str) -> Vec2 {
    let points = settings.paper_mm().map(|n| n * 72. / 25.4);
    let header = crate::pdf_header::paper_layout(name, "", "", points, true);
    egui::vec2(
        (points[0] - 84.) as f32,
        (header.body_top - 42.).max(1.) as f32,
    )
}

pub(super) fn normalized(rect: Rect, size: Vec2) -> [f32; 4] {
    let p = rect.min.to_vec2() / size;
    let s = rect.size() / size;
    [p.x, p.y, s.x, s.y]
}

pub(super) fn frame(block: &DrawingBlock, size: Vec2) -> Rect {
    let [x, y, w, h] = block.frame.map(|v| if v.is_finite() { v } else { 0. });
    let span = egui::vec2(w, h).clamp(Vec2::splat(0.005), Vec2::splat(1.));
    let pos = egui::vec2(x, y).clamp(Vec2::ZERO, Vec2::splat(1.) - span);
    Rect::from_min_size((pos * size).to_pos2(), span * size)
}

pub(super) fn view_label(orientation: u8) -> &'static str {
    if orientation == 8 {
        tr!("drawings.section_aa")
    } else if orientation == projection::BACK_TURNED {
        tr!("drawings.back_turned")
    } else {
        screenshots::view_labels()[orientation.clamp(1, 7) as usize]
    }
}
pub(super) fn scale(
    sheet: &DrawingSheet,
    orientation: u8,
    override_scale: Option<u16>,
) -> Option<u16> {
    if orientation == 7 {
        return None;
    }
    override_scale.or(sheet.scale).filter(|&n| n > 0)
}

#[derive(PartialEq)]
struct SourceKey {
    revision: u64,
    object: Option<u64>,
    exploded: bool,
    joint: Option<benchup_core::joint_drawing::JointSheet>,
    timber: bool,
    machining: DrawingMachining,
    dimensions: bool,
    smooth_curves: bool,
    units: benchup_core::UnitSettings,
    language: benchup_core::i18n::Language,
    grain: bool,
    bores: bool,
}

pub(super) struct Source {
    key: SourceKey,
    pub(super) doc: Document,
    pub(super) details: SheetDetails,
    pub(super) parts: Vec<SheetPart>,
    pub(super) entities: renderer::EntityCache,
    points: Vec<DVec3>,
    bounds: Option<(DVec3, DVec3)>,
    runs: OnceLock<EdgeRuns>,
    // Hidden spans affect both the retained paths and edge picking.
    projections: BTreeMap<(u8, bool), Arc<Projection>>,
}

impl Source {
    pub fn update(
        cache: &mut Option<Self>,
        scene: &Scene,
        set: &DrawingSet,
        index: usize,
        units: benchup_core::UnitSettings,
        revision: u64,
        editing: bool,
    ) -> Result<(), String> {
        let sheet = &set.sheets[index];
        // A timber is marked out in whole millimetres, whatever the project uses.
        let units = if sheet.timber { whole_millimetres(units) } else { units };
        let key = SourceKey {
            revision,
            object: sheet.object,
            exploded: sheet.exploded,
            joint: sheet.joint.clone(),
            timber: sheet.timber,
            machining: sheet.machining,
            dimensions: sheet.dimensions,
            smooth_curves: scene.display.smooth_curves,
            units,
            language: benchup_core::i18n::current_language(),
            grain: scene.cut_layout.respect_grain,
            bores: editing || !sheet.annotations.is_empty(),
        };
        if cache.as_ref().is_some_and(|s| s.key == key) {
            return Ok(());
        }
        let (doc, mut details) = scene.capture_sheet(set, index, units)?;
        if editing && sheet.object.is_none() && sheet.annotations.is_empty() {
            details.bores = layout::bores(&scene.geometry.stock, None, None);
        }
        let mut entities = renderer::EntityCache::default();
        entities.update(&doc.model);
        if key.bores && !sheet.exploded {
            layout::finished_rims(&doc.model, &entities, &mut details.bores);
        }
        let mut parts = sheet_parts_with_marks(
            &doc.model,
            units,
            &entities,
            !sheet.exploded,
            &details.marks,
            details.joints.as_ref(),
        );
        if let ([part], Some(quantity)) = (parts.as_mut_slice(), details.quantity) {
            part.quantity = quantity;
        }
        let (points, bounds) = screenshots::capture_points(&doc.model, &entities);
        *cache = Some(Self {
            key,
            doc,
            details,
            parts,
            entities,
            points,
            bounds,
            runs: OnceLock::new(),
            projections: BTreeMap::new(),
        });
        Ok(())
    }

    fn template(&self, sheet: &DrawingSheet, settings: &Settings, size: Vec2) -> Vec<DrawingBlock> {
        if let Some(blocks) = &sheet.blocks {
            return blocks.clone();
        }
        if sheet.timber && self.details.part.is_some() {
            return self.timber_template(size);
        }
        let mut blocks = Vec::new();
        let mut add = |id, rect: Rect, content| {
            blocks.push(DrawingBlock {
                id,
                frame: normalized(rect, size),
                content,
            });
        };
        let footer = self.details.footer(size, self.parts.len()).unwrap();
        let top = (size.y - footer.height).max(1.);
        let area = [10000, 10000];
        let views = sheet_views(settings, sheet);
        for (i, &orientation) in views.iter().enumerate() {
            let tile = sheet_view_tile(area, settings.landscape, views.len(), i);
            let ([x, y], [w, h]) = layout::view_rect(sheet, orientation, area, tile);
            let factor = egui::vec2(size.x, top) / 10000.;
            let mut rect = Rect::from_min_size(
                (egui::vec2(x as f32, y as f32) * factor).to_pos2(),
                egui::vec2(w as f32, h as f32) * factor,
            );
            if !sheet
                .view_layout
                .get(&(orientation as u8))
                .is_some_and(|v| v.frame.is_some())
            {
                rect = rect.shrink(4.);
            }
            let scale = sheet
                .view_layout
                .get(&(orientation as u8))
                .and_then(|v| v.scale);
            add(
                orientation as u32,
                rect,
                DrawingContent::View {
                    orientation: orientation as u8,
                    scale,
                    back_edges: None,
                    dimensions: Default::default(),
                },
            );
        }
        let offset = egui::vec2(0., top);
        if self.details.part.is_some() {
            add(
                9,
                Rect::from_min_size(offset.to_pos2(), egui::vec2(size.x, 32.)),
                DrawingContent::Stock,
            );
        }
        if let Some(r) = footer.parts {
            add(10, r.translate(offset), DrawingContent::Parts);
        }
        if let Some(r) = footer.notes {
            add(
                11,
                r.translate(offset),
                if sheet.exploded {
                    DrawingContent::Sequence
                } else {
                    DrawingContent::Machining
                },
            );
        }
        add(12, footer.title.translate(offset), DrawingContent::Title);
        if sheet.view_layout.values().all(|v| v.frame.is_none()) {
            align_template(
                &mut blocks,
                views.len(),
                settings.landscape,
                size,
                sheet.template_grid_mm.map(grid_step).unwrap_or(1.),
                self.parts.len(),
            );
        }
        blocks
    }
}

/// The sides of a timber in the order it is rolled: the lower edge of each is
/// the upper edge of the next. The views share the ids of the usual template.
pub(super) const TIMBER_SIDES: [(u32, u8); 4] = [(1, 1), (2, 2), (6, 6), (13, projection::BACK_TURNED)];
const TIMBER_ENDS: [(u32, u8); 2] = [(4, 4), (5, 5)];

fn whole_millimetres(units: benchup_core::UnitSettings) -> benchup_core::UnitSettings {
    let mut units = benchup_core::UnitSettings {
        length: benchup_core::LengthUnit::Millimeters,
        length_format: benchup_core::LengthFormat::Decimal,
        ..units
    };
    units.precision.length = Some(0);
    units
}

impl Source {
    /// Four sides over the full width, the two ends when there is room, and
    /// the size beside the title block. One part needs no parts list.
    fn timber_template(&self, size: Vec2) -> Vec<DrawingBlock> {
        let mut blocks = Vec::new();
        let mut add = |id, rect: Rect, content| {
            blocks.push(DrawingBlock { id, frame: normalized(rect, size), content });
        };
        let view = |orientation| DrawingContent::View {
            orientation,
            scale: None,
            back_edges: None,
            dimensions: Default::default(),
        };
        let row = |y: f32, h: f32| Rect::from_min_size(egui::pos2(0., y), egui::vec2(size.x, h));
        let title = (size.x * 0.36).clamp(TITLE_WIDTH.min(size.x * 0.5), 400.);
        let mut bottom = size.y - TITLE_HEIGHT;
        let mut left = row(bottom, TITLE_HEIGHT);
        let right = Rect::from_min_max(egui::pos2(size.x - title, bottom), left.max);
        left.max.x = right.left() - 8.;
        add(12, right, DrawingContent::Title);
        add(9, left, DrawingContent::Stock);
        if self.details.machining.schedule().next().is_some() {
            let height = self.details.machining.preferred_height().min(size.y * 0.2);
            bottom -= height;
            add(11, row(bottom, height), DrawingContent::Machining);
        }
        // Leave each side room for its row of numbers.
        let ends = if bottom > 4. * 90. + 90. { (bottom * 0.2).min(130.) } else { 0. };
        let height = (bottom - ends) / 4.;
        for (i, (id, orientation)) in TIMBER_SIDES.into_iter().enumerate() {
            add(id, row(i as f32 * height, height), view(orientation));
        }
        if ends > 0. {
            for (i, (id, orientation)) in TIMBER_ENDS.into_iter().enumerate() {
                let at = egui::pos2(size.x * 0.5 * i as f32, bottom - ends);
                add(id, Rect::from_min_size(at, egui::vec2(size.x * 0.5, ends)), view(orientation));
            }
        }
        blocks
    }
}

/// A filled triangle marks the primary face, an open one the secondary.
fn reference_mark(ink: &mut Ink, at: Pos2, filled: bool) {
    let corner = |x: f32, y: f32| at + egui::vec2(x, y);
    for (a, b) in [((0., 9.), (4.5, 0.)), ((4.5, 0.), (9., 9.)), ((9., 9.), (0., 9.))] {
        ink.line(corner(a.0, a.1), corner(b.0, b.1), 1.);
    }
    if filled {
        for i in 1..9 {
            let y = i as f32;
            ink.line(corner(4.5 - y * 0.5, y), corner(4.5 + y * 0.5, y), 1.2);
        }
    }
}

const TABLE_HEADING: f32 = 13.;
const MIN_ROW: f32 = 12.;
const TITLE_HEIGHT: f32 = 44.;
const TITLE_WIDTH: f32 = 200.;

/// Place the schedule and title independently against the last printable
/// grid line. Only the taller block reserves space below the views.
fn align_template(
    blocks: &mut [DrawingBlock],
    count: usize,
    landscape: bool,
    size: Vec2,
    mut step: f32,
    part_count: usize,
) {
    let (views, footer) = blocks.split_at_mut(count);
    let [columns, rows] = view_grid(count, landscape);
    let rows = if count == 0 { 0 } else { rows };
    let has_parts = part_count > 0;
    let stock = footer
        .iter()
        .any(|b| matches!(b.content, DrawingContent::Stock));
    let notes = footer
        .iter()
        .find(|b| {
            matches!(
                b.content,
                DrawingContent::Machining | DrawingContent::Sequence
            )
        })
        .map(|b| frame(b, size).height());
    // On very narrow paper, use two columns of fields instead of cutting
    // four columns down to illegible widths.
    let narrow = has_parts && size.x < TITLE_WIDTH + 180. + 8.;
    let min_width = if narrow {
        TITLE_WIDTH * 0.5
    } else {
        TITLE_WIDTH
    };
    let min_height = if narrow {
        TITLE_HEIGHT * 2.
    } else {
        TITLE_HEIGHT
    };
    // A multi-line project name can consume most of a very small page.
    // Scale minimums down only if the printable area itself is too short.
    let stock_min = if stock { 32. } else { 0. };
    let note_min = if notes.is_some() { 28. } else { 0. };
    let shrink = (size.y * 0.8 / (min_height + stock_min + note_min)).min(1.);
    let parts_width = if has_parts {
        if narrow { 160. } else { 180. }
    } else {
        0.
    };
    // Subdivide an oversized pitch only if the minimum rows or columns
    // cannot fit, as can happen on A5 with a 50 mm grid.
    let (width, height, gap, title_min, title_height, stock_height, notes_min) = loop {
        let width = (size.x / step).floor() as u32;
        let height = (size.y / step).floor() as u32;
        let cells = |points: f32| (points / step).ceil() as u32;
        let gap = if has_parts { cells(8.) } else { 0 };
        let title_min = cells(min_width);
        let title_height = cells(min_height * shrink);
        let stock_height = cells(stock_min * shrink);
        let notes_min = cells(note_min * shrink);
        let parts_min = cells(parts_width);
        if width >= columns.max(title_min + gap + parts_min)
            && height >= rows + stock_height + notes_min + title_height
        {
            break (
                width,
                height,
                gap,
                title_min,
                title_height,
                stock_height,
                notes_min,
            );
        }
        step *= 0.5;
    };
    let cells = |points: f32| (points / step).ceil() as u32;
    let title_width = ((size.x * 0.36).min(400.) / step).round() as u32;
    let title_width = title_width.clamp(title_min, width - gap - cells(parts_width));
    let table_height = if has_parts {
        cells(TABLE_HEADING + MIN_ROW * (1. + part_count as f32))
    } else {
        0
    };
    // Keep space for views and let long schedules continue on the next page.
    let budget =
        (height - stock_height - rows).min(height.div_ceil(2).max(title_height + notes_min));
    let notes_height = notes.map_or(0, |h| cells(h).clamp(notes_min, budget - title_height));
    let parts_height = table_height.min(budget - notes_height);
    let bottom = height - title_height.max(parts_height) - notes_height - stock_height;
    for block in footer {
        let (x, y, w, h) = match block.content {
            DrawingContent::Title => (
                width - title_width,
                height - title_height,
                title_width,
                title_height,
            ),
            DrawingContent::Parts => (
                0,
                height - parts_height,
                width - title_width - gap,
                parts_height,
            ),
            DrawingContent::Stock => (0, bottom, width, stock_height),
            _ => (0, bottom + stock_height, width, notes_height),
        };
        block.frame = normalized(
            Rect::from_min_size(
                (egui::vec2(x as f32, y as f32) * step).to_pos2(),
                egui::vec2(w as f32, h as f32) * step,
            ),
            size,
        );
    }
    for (i, block) in views.iter_mut().enumerate() {
        let ([x, y], [w, h]) = sheet_view_tile([width, bottom], landscape, count, i);
        block.frame = normalized(
            Rect::from_min_size(
                egui::pos2(x as f32 * step, y as f32 * step),
                egui::vec2(w as f32, h as f32) * step,
            ),
            size,
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LabelId {
    Printed(DrawingTarget),
    Annotation(usize),
}

/// Sparse interaction geometry in paper points. Neither the pick bounds nor
/// the current selection are drawn into the PDF.
#[derive(Clone, Copy)]
pub(super) struct Label {
    pub id: LabelId,
    pub bounds: Rect,
    pub line: Option<[Pos2; 2]>,
    /// A center relative to the view origin or an offset from a measured edge.
    pub position: Vec2,
}

impl Label {
    pub fn normal(self) -> Option<Vec2> {
        let [a, b] = self.line?;
        let d = (b - a).normalized();
        Some(egui::vec2(-d.y, d.x))
    }
}

pub(super) struct PartChoice {
    pub target: DrawingTarget,
    pub title: String,
    number: usize,
    pub anchor: projection::PartAnchor,
    point: Pos2,
}

pub(super) struct PlacedView {
    pub parts: Vec<PartChoice>,
    pub projection: Arc<Projection>,
    pub origin: Pos2,
    pub factor: f32,
    pub dimensions: Vec<DrawingEdge>,
    pub labels: Vec<Label>,
    pub printed_parts: BTreeSet<u64>,
    concealed_parts: BTreeSet<u64>,
}

impl PlacedView {
    /// Both the base drawing and any per-instance occlusion paths belong to this view.
    pub fn strokes(&self) -> impl Iterator<Item = &Arc<renderer::drawing_lines::Paths>> {
        self.projection.strokes(&self.concealed_parts)
    }

    pub fn part_at(&self, p: Pos2) -> Option<(&PartChoice, u64)> {
        let (face, row) = self.projection.pick_face((p - self.origin) / self.factor)?;
        let index = self
            .parts
            .binary_search_by_key(&(row + 1), |part| part.number)
            .ok()?;
        Some((&self.parts[index], face))
    }

    pub fn nearest(&self, p: Pos2, radius: f32) -> Option<Edge> {
        self.projection
            .nearest((p - self.origin) / self.factor, radius / self.factor)
    }
    pub fn ends(&self, edge: Edge) -> [Pos2; 2] {
        edge.ends.map(|p| self.origin + p * self.factor)
    }

    pub fn highlight(
        &self,
        painter: &egui::Painter,
        paper: Pos2,
        zoom: f32,
        edge: Edge,
        stroke: Stroke,
    ) {
        let [start, end] = edge.highlight;
        let origin = paper + self.origin.to_vec2() * zoom;
        let scale = self.factor * zoom;
        if start == end {
            painter.line_segment(edge.ends.map(|p| origin + p * scale), stroke);
        } else {
            self.projection
                .highlights
                .highlight(painter, origin, scale, start..end, stroke);
        }
    }
}

pub(super) struct Layer {
    pub rect: Rect,
    pub view: Option<PlacedView>,
    pub(super) ink: Ink,
}

pub(super) struct Page {
    pub header_title: String,
    pub tolerances: DrawingTolerances,
    pub units: benchup_core::UnitSettings,
    pub blocks: Vec<DrawingBlock>,
    pub layers: Vec<Layer>,
    pub size: Vec2,
    pub picks: Vec<layout::ViewPick>,
    pub available: OnceLock<Vec<DrawingTool>>,
    pub review: Vec<String>,
    pub issue: Option<String>,
    pub appendix: Vec<String>,
    /// What "Dimension from zero" would place on a timber sheet.
    pub running: Vec<benchup_core::document::DrawingAnnotation>,
    /// The parts a joint sheet can show, with their names.
    pub joints: Option<Vec<(benchup_core::joint_drawing::Neighbour, String)>>,
}

impl Page {
    pub fn build(
        source: &mut Source,
        scene: &Scene,
        set: &DrawingSet,
        index: usize,
        settings: &Settings,
        editing: bool,
    ) -> Self {
        let sheet = &set.sheets[index];
        let info = DrawingSheetInfo::for_sheet(set, index, &scene.geometry.stock);
        source.details.sheet_info = Some(info.clone());
        let header_title = sheet_heading(&scene.name, &info.title);
        let size = body_size(settings, &header_title);
        let blocks = source.template(sheet, settings, size);
        let mut page = Self {
            header_title,
            tolerances: set.tolerances,
            units: source.key.units,
            blocks,
            layers: Vec::new(),
            size,
            picks: Vec::new(),
            available: OnceLock::new(),
            review: Vec::new(),
            issue: None,
            appendix: Vec::new(),
            running: Vec::new(),
            joints: source.details.joints.as_ref().map(|joints| joints.neighbours.clone()),
        };
        if let Some(joints) = &source.details.joints {
            page.review.extend(joints.locked.iter().map(|name| tr!("drawings.joint_locked", name = name)));
        }
        let cut = sheet
            .section
            .zip(source.bounds)
            .and_then(|(s, bounds)| layout::cut_plane(s, bounds));
        let units = source.key.units;
        let mut issues = Vec::new();
        let mut drawn = BTreeSet::new();
        if source.details.omitted_design_dimensions {
            page.review.push(tr!("drawings.legacy_dimensions").into());
        }
        for block in &page.blocks {
            let rect = frame(block, size);
            let mut ink = Ink::default();
            let mut view = None;
            match &block.content {
                DrawingContent::View {
                    orientation,
                    scale: fixed,
                    back_edges,
                    dimensions,
                } => {
                    let o = *orientation;
                    let plane = cut.filter(|_| o == 8);
                    let back_edges = back_edges.unwrap_or(sheet.back_edges);
                    let key = (o, back_edges);
                    if source.projections.get(&key).is_some_and(|v| v.cut != plane) {
                        source.projections.remove(&key);
                    }
                    let runs = source
                        .runs
                        .get_or_init(|| EdgeRuns::new(&source.doc.model, &source.entities, source.key.smooth_curves));
                    let projection = source
                        .projections
                        .entry(key)
                        .or_insert_with(|| {
                            Arc::new(Projection::new(
                                &source.doc.model,
                                &source.entities,
                                runs,
                                &source.points,
                                o,
                                plane,
                                back_edges,
                                &source.parts,
                            ))
                        })
                        .clone();
                    if source.points.is_empty() {
                        issues.push(
                            tr!("interchange.there_is_no_visible_geometry_to_export").to_owned(),
                        );
                    }
                    if projection.empty_cut {
                        issues.push(tr!("drawings.empty_section").to_owned());
                    }
                    if page
                        .layers
                        .iter()
                        .any(|l| l.view.is_some() && rect.intersect(l.rect).size().min_elem() > 0.1)
                    {
                        issues.push(tr!("drawings.overlapping_views").to_owned());
                    }
                    let physical = scale(sheet, o, *fixed);
                    let dimensions = dimensions
                        .get(&o)
                        .map(|ids| runs.resolve(ids))
                        .unwrap_or_else(|| {
                            // Older sheets could have a repositioned default dimension
                            // without an explicit list. Keep only those the user placed.
                            sheet
                                .placements
                                .iter()
                                .filter_map(|p| match p.target {
                                    DrawingTarget::Dimension(edge)
                                        if p.view == block.id
                                            && p.orientation == o
                                            && projection.edges.contains_key(&edge) =>
                                    {
                                        Some(edge)
                                    }
                                    _ => None,
                                })
                                .collect()
                        });
                    let margin = (rect.height() * 0.18).clamp(10., 30.);
                    let inset = egui::vec2((rect.width() * 0.15).min(55.), margin);
                    let area = rect.shrink2(inset);
                    let fit = (area.size().max(Vec2::splat(1.))
                        / projection.span.max(Vec2::splat(1e-7)))
                    .min_elem();
                    let (physical, factor) = if source.details.joints.is_some() {
                        joints::view_scale(fixed.or(sheet.scale), units, &projection.camera, fit)
                    } else {
                        (physical, physical.map_or(fit, |n| PT_MM * 1000. / f32::from(n)))
                    };
                    if physical.is_some() && factor > fit + 0.01 {
                        issues.push(tr!("drawings.scale_crops_view").to_owned());
                    }
                    let origin = rect.center();
                    let mut camera = projection.camera.clone();
                    camera.fov =
                        2. * (f64::from(rect.height() / factor) / (2. * camera.distance)).atan();
                    let mut placed = PlacedView {
                        parts: Vec::new(),
                        projection,
                        origin,
                        factor,
                        dimensions,
                        labels: Vec::new(),
                        printed_parts: BTreeSet::new(),
                        concealed_parts: BTreeSet::new(),
                    };
                    let face = source.details.part.as_ref().and_then(|_| match o {
                        1 => Some("Z+"),
                        2 => Some("Y−"),
                        3 | projection::BACK_TURNED => Some("Y+"),
                        4 => Some("X−"),
                        5 => Some("X+"),
                        6 => Some("Z−"),
                        _ => None,
                    });
                    let side = TIMBER_SIDES.iter().position(|side| sheet.timber && *side == (block.id, o));
                    let mut heading = rect.min + egui::vec2(4., 7.);
                    if let (Some(side), Some(part)) = (side, &source.details.part) {
                        // The mark stands on the face itself: 1 looks up, 2 and 4 to the sides.
                        let looks = [DVec3::Z, DVec3::NEG_Y, DVec3::NEG_Z, DVec3::Y][side];
                        let primary = part.primary && side == 0;
                        if primary || part.secondary.is_some_and(|s| s.dot(looks) > 0.5) {
                            reference_mark(&mut ink, heading + egui::vec2(10., -4.5), primary);
                            heading.x += 12.;
                        }
                        ink.label(rect.min + egui::vec2(4., 7.), (side + 1).to_string(), 11., false);
                        heading.x += 14.;
                        page.running.extend(running::suggest(
                            source, runs, &placed, rect, block.id,
                            // Across from the arris the two reference faces share.
                            match side {
                                0 => part.secondary.is_some_and(|s| s.y > 0.5),
                                1 => part.primary,
                                2 => part.secondary.is_none_or(|s| s.y < 0.),
                                _ => !part.primary,
                            },
                        ));
                    }
                    let label = if sheet.exploded && o == 7 {
                        tr!("drawings.exploded_isometric")
                    } else {
                        view_label(o)
                    };
                    let title = if sheet.timber && side.is_some() {
                        physical.map_or(String::new(), |n| format!("1:{n}"))
                    } else {
                        format!(
                            "{label}{}   ·   {}",
                            face.map_or(String::new(), |s| format!(" · {s}")),
                            sheet_scale(physical)
                        )
                    };
                    fit_text(
                        &mut ink,
                        heading,
                        &title,
                        10.,
                        rect.right() - heading.x - 4.,
                    );
                    ink.color(ANNOTATION_INK);
                    let placements: BTreeMap<_, _> = sheet
                        .placements
                        .iter()
                        .filter(|p| p.view == block.id && p.orientation == o)
                        .filter(|p| p.position.iter().all(|v| v.is_finite()))
                        .map(|p| (p.target, (Vec2::from(p.position) * rect.size(), p.face)))
                        .collect();
                    let tolerances: BTreeMap<_, _> = sheet
                        .edge_tolerances
                        .iter()
                        .filter(|t| t.view == block.id && t.orientation == o)
                        .map(|t| (t.edge, t.tolerance))
                        .collect();
                    if let Some(joints) = &source.details.joints {
                        let project = |p| camera.project(p, dv(rect.size())).map(|v| rect.min + pv(v));
                        joints::paint(source, joints, project, rect, units, &mut ink);
                    }
                    let mut occupied = Vec::new();
                    for id in &placed.dimensions {
                        if let Some(&edge) = placed.projection.edges.get(id) {
                            let target = DrawingTarget::Dimension(*id);
                            let start = ink.start_target();
                            let label = dimension(
                                &mut ink,
                                rect,
                                placed.ends(edge),
                                &tolerance::length(
                                    units,
                                    edge.length,
                                    page.tolerances
                                        .resolve(DrawingTool::Edge, tolerances.get(id).copied()),
                                ),
                                &occupied,
                                target,
                                placements.get(&target).map(|p| p.0),
                            );
                            occupied.push(label.bounds);
                            ink.end_target(start, label.id);
                            placed.labels.push(label);
                        } else {
                            issues.push(tr!("drawings.missing_edge").to_owned());
                        }
                    }
                    for (n, annotation) in sheet
                        .annotations
                        .iter()
                        .enumerate()
                        .filter(|(_, a)| a.view == block.id)
                    {
                        let start = ink.start_target();
                        let effective = page
                            .tolerances
                            .resolve(annotation.kind, annotation.tolerance);
                        let geometry = if annotation.kind == DrawingTool::Distance {
                            layout::distance_ink(annotation, &placed, &source.details.bores, rect, units, effective, &mut ink)
                        } else if annotation.kind == DrawingTool::Angle
                            && annotation.anchors.len() == 2
                        {
                            angle::render(&placed, rect, annotation, units, effective, &mut ink)
                                .map(|bounds| (bounds, None))
                        } else {
                            // Older angles use three point anchors.
                            layout::annotation_ink(
                                annotation,
                                &source.doc.model,
                                &source.details.bores,
                                plane,
                                &camera,
                                rect,
                                rect,
                                units,
                                effective,
                                &mut ink,
                            )
                        };
                        ink.end_target(start, LabelId::Annotation(n));
                        match geometry {
                            Some((bounds, line)) if bounds.is_positive() => {
                                placed.labels.push(Label {
                                    id: LabelId::Annotation(n),
                                    bounds,
                                    line,
                                    position: Vec2::from(annotation.label) * rect.size(),
                                })
                            }
                            Some(_) => (),
                            None => issues.push(tr!("drawings.broken_annotation", number = n + 1)),
                        }
                    }
                    if source.details.part.is_some() && !sheet.timber && o != 7 && o != 8 {
                        layout::paint_part_origin(&camera, rect, &mut ink);
                    }
                    let hidden = sheet
                        .hidden_indicators
                        .iter()
                        .filter(|(id, orientation, _)| *id == block.id && *orientation == o)
                        .map(|&(_, _, target)| target)
                        .collect();
                    extras(
                        &mut ink,
                        source,
                        &camera,
                        rect,
                        cut,
                        o,
                        &mut placed,
                        &mut drawn,
                        &placements,
                        &hidden,
                    );
                    ink.color(DRAWING_INK);
                    if editing && !sheet.exploded {
                        page.picks.push(layout::ViewPick::new(
                            source, runs, &placed, camera, rect, block.id,
                        ));
                    }
                    view = Some(placed);
                }
                DrawingContent::Title => title_block(
                    &mut ink,
                    rect,
                    &info,
                    &scene.name,
                    units,
                    uniform_scale(sheet),
                ),
                DrawingContent::Parts => {
                    let mut rows = vec![vec![
                        tr!("estimate_pdf.item").into(),
                        tr!("cutting_view.parts").into(),
                        tr!("cutting_plan.qty").into(),
                        tr!("sidebar.dimensions").into(),
                        tr!("sidebar.materials").into(),
                    ]];
                    rows.extend(source.parts.iter().enumerate().map(|(i, p)| {
                        vec![
                            (i + 1).to_string(),
                            p.name.clone(),
                            p.quantity.to_string(),
                            p.dimensions.clone(),
                            p.material.clone(),
                        ]
                    }));
                    let columns = schedule_columns(&rows, rect.width());
                    table(
                        &mut ink,
                        rect,
                        Some(tr!("drawings.parts_schedule")),
                        &rows,
                        &columns,
                        &mut page.appendix,
                    );
                }
                DrawingContent::Table(text) => {
                    let rows: Vec<Vec<String>> = text
                        .lines()
                        .map(|s| s.split('|').map(|v| v.trim().to_owned()).collect())
                        .collect();
                    let cols = rows.iter().map(Vec::len).max().unwrap_or(1);
                    table(
                        &mut ink,
                        rect,
                        None,
                        &rows,
                        &vec![1. / cols as f32; cols],
                        &mut page.appendix,
                    );
                }
                DrawingContent::Machining => {
                    let lines = source.details.machining.schedule().collect::<Vec<_>>();
                    notes(
                        &mut ink,
                        rect,
                        Some(tr!("drawings.machining")),
                        &lines,
                        &mut page.appendix,
                    );
                }
                DrawingContent::Sequence => {
                    let lines = info
                        .steps()
                        .enumerate()
                        .map(|(i, s)| format!("{}. {s}", i + 1))
                        .collect::<Vec<_>>();
                    notes(
                        &mut ink,
                        rect,
                        Some(tr!("drawings.assembly_sequence")),
                        &lines,
                        &mut page.appendix,
                    );
                }
                DrawingContent::Stock if sheet.timber => {
                    let size = source.details.timber_header().unwrap_or_default();
                    let marks = source.details.part.as_ref().is_some_and(|p| p.primary || p.secondary.is_some());
                    let hint = if marks { tr!("drawings.timber_zero_faces") } else { tr!("drawings.timber_zero") };
                    ink.label(rect.min + egui::vec2(4., 10.), size, 11., false);
                    fit_text(&mut ink, rect.min + egui::vec2(4., 26.), hint, 9., rect.width() - 8.);
                }
                DrawingContent::Stock => {
                    if let Some(header) = source.details.part_header(units) {
                        notes(
                            &mut ink,
                            rect,
                            None,
                            &[header, tr!("drawings.stock_zero").into()],
                            &mut page.appendix,
                        );
                    }
                }
                DrawingContent::Note(text) => {
                    ink.color(ANNOTATION_INK);
                    let lines = text.lines().map(str::to_owned).collect::<Vec<_>>();
                    notes(&mut ink, rect, None, &lines, &mut page.appendix);
                    ink.color(DRAWING_INK);
                }
            }
            page.layers.push(Layer { rect, view, ink });
        }
        if !page.appendix.is_empty() {
            page.review.push(tr!("drawings.continuation").into());
        }
        page.issue = issues.first().cloned();
        for issue in issues {
            if !page.review.contains(&issue) {
                page.review.push(issue);
            }
        }
        page
    }

    pub fn paint(&self, painter: &egui::Painter, body: Rect) {
        self.paint_preview(painter, body, None);
    }

    pub fn paint_preview(
        &self,
        painter: &egui::Painter,
        body: Rect,
        placing: Option<&layout::PartPlacement>,
    ) {
        let zoom = body.width() / self.size.x;
        for (block, layer) in self.blocks.iter().zip(&self.layers) {
            let rect = Rect::from_min_size(
                body.min + layer.rect.min.to_vec2() * zoom,
                layer.rect.size() * zoom,
            );
            let clip = painter.clip_rect().intersect(rect);
            if !clip.is_positive() {
                continue;
            }
            if matches!(
                block.content,
                DrawingContent::Title | DrawingContent::Parts | DrawingContent::Table(_)
            ) {
                layer.ink.paint_table_at(painter, rect, body.min, zoom);
                continue;
            }
            let p = painter.with_clip_rect(clip);
            if let Some(v) = &layer.view {
                for paths in v.strokes() {
                    paths.paint(
                        &p,
                        painter.clip_rect(),
                        body.min + v.origin.to_vec2() * zoom,
                        v.factor * zoom,
                        zoom,
                        0.,
                    );
                }
            }
            let base = placing
                .filter(|part| part.view == block.id)
                .and_then(|part| part.base.as_ref());
            base.unwrap_or(&layer.ink).paint_at(&p, body.min, zoom);
        }
    }

    pub fn into_pdf_pages(
        self,
        paper_mm: [f64; 2],
        sheet_title: &str,
    ) -> impl Iterator<Item = screenshots::PdfImage> + use<> {
        let header = self.header_title.clone();
        let appendix =
            screenshots::drawing_continuation(paper_mm, &header, sheet_title, &self.appendix);
        std::iter::once(screenshots::PdfImage::vector(self.into_ink(), &header)).chain(
            appendix
                .into_iter()
                .map(move |lines| screenshots::PdfImage::continuation(&header, lines)),
        )
    }

    pub fn into_ink(self) -> Ink {
        let mut ink = Ink::default();
        for layer in self.layers {
            ink.clip(layer.rect);
            if let Some(view) = layer.view {
                for &[ax, ay, bx, by, width, dash] in
                    view.strokes().flat_map(|paths| &paths.segments)
                {
                    let a = view.origin + egui::vec2(ax, ay) * view.factor;
                    let b = view.origin + egui::vec2(bx, by) * view.factor;
                    if dash != 0. {
                        ink.dashed(a, b, width, dash < 0.);
                    } else {
                        ink.line(a, b, width);
                    }
                }
            }
            ink.extend(layer.ink);
            ink.end_clip();
        }
        ink
    }
}

fn fit_text(ink: &mut Ink, p: Pos2, text: &str, size: f32, width: f32) -> bool {
    let measured = crate::pdf_header::paper_width(text, 1.) as f32;
    let available = width.max(0.) / measured.max(1.);
    let font = size.min(available).max(6.);
    let fits = available >= 6. || text.is_empty();
    let text = if fits {
        text.to_owned()
    } else {
        let mut w = 3. * font;
        let mut prefix: String = text
            .chars()
            .take_while(|ch| {
                w +=
                    crate::pdf_header::paper_width(ch.encode_utf8(&mut [0; 4]), font as f64) as f32;
                w <= width
            })
            .collect();
        prefix.push_str("...");
        prefix
    };
    ink.label(p, text, font, false);
    fits
}

fn title_block(
    ink: &mut Ink,
    rect: Rect,
    info: &DrawingSheetInfo,
    project: &str,
    units: benchup_core::UnitSettings,
    denominator: Option<u16>,
) {
    let scale = denominator.map_or_else(
        || tr!("drawings.see_view_scales").to_owned(),
        |n| sheet_scale(Some(n)),
    );
    let fields = [
        (tr!("drawings.project"), project),
        (tr!("drawings.drawing"), info.title.as_str()),
        (tr!("tools.scale"), scale.as_str()),
        (tr!("sidebar.units"), units.length.symbol()),
        (tr!("drawings.designer"), info.designer.as_str()),
        (tr!("drawings.client"), info.client.as_str()),
        (tr!("drawings.revision"), info.revision.as_str()),
        (tr!("drawings.sheet"), info.page.as_str()),
    ];
    let columns = if rect.width() < TITLE_WIDTH - 0.01 && rect.height() >= TITLE_HEIGHT * 2. - 0.01
    {
        2
    } else {
        4
    };
    // Keep the outer rules inside the clip, including in the PDF.
    let rect = rect.shrink(0.4);
    let rows = fields.len() / columns;
    let cell = rect.size() / egui::vec2(columns as f32, rows as f32);
    for i in 0..=columns {
        let x = rect.left() + i as f32 * cell.x;
        ink.line(egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom()), 0.8);
    }
    for i in 0..=rows {
        let y = rect.top() + i as f32 * cell.y;
        ink.line(egui::pos2(rect.left(), y), egui::pos2(rect.right(), y), 0.8);
    }
    for (i, (label, value)) in fields.iter().enumerate() {
        let p = rect.min + egui::vec2((i % columns) as f32, (i / columns) as f32) * cell;
        fit_text(
            ink,
            p + egui::vec2(3., cell.y * 0.26),
            &label.to_uppercase(),
            7.5,
            cell.x - 6.,
        );
        fit_text(
            ink,
            p + egui::vec2(3., cell.y * 0.70),
            if value.trim().is_empty() {
                "—"
            } else {
                value
            },
            10.,
            cell.x - 6.,
        );
    }
}

// Reserve enough room for the actual values at fit_text's minimum size
// before sharing spare width. A fixed split can truncate dimensions on
// portrait sheets while leaving the name and quantity columns half empty.
fn schedule_columns(rows: &[Vec<String>], width: f32) -> [f32; 5] {
    let shares = [0.07, 0.29, 0.09, 0.35, 0.20];
    let minimum: [f32; 5] = std::array::from_fn(|i| {
        rows.iter()
            .map(|row| crate::pdf_header::paper_width(&row[i], 6.) as f32)
            .fold(0., f32::max)
            + 6.1
    });
    let spare = width - minimum.iter().sum::<f32>();
    if spare < 0. {
        // Incomplete rows are repeated in full on a continuation page.
        return shares;
    }
    std::array::from_fn(|i| (minimum[i] + spare * shares[i]) / width)
}

fn table(
    ink: &mut Ink,
    rect: Rect,
    heading: Option<&str>,
    rows: &[Vec<String>],
    columns: &[f32],
    appendix: &mut Vec<String>,
) {
    let header = if heading.is_some() { TABLE_HEADING } else { 0. };
    let available = (rect.height() - header).max(0.);
    let row_height = (available / rows.len().max(1) as f32).clamp(MIN_ROW, 18.);
    let mut y = rect.top();
    if let Some(label) = heading {
        // Keep the last rule on the bottom edge, including short schedules
        // with spare grid space and long ones with a partial row left over.
        let visible = rows
            .len()
            .min(((available + 0.01) / row_height).floor() as usize);
        y = rect.bottom() - header - row_height * visible as f32;
        fit_text(
            ink,
            egui::pos2(rect.left() + 4., y + header * 0.5),
            &label.to_uppercase(),
            10.,
            rect.width() - 8.,
        );
        y += header;
    }
    let mut overflow = false;
    for row in rows {
        if y + row_height > rect.bottom() + 0.01 {
            overflow = true;
            break;
        }
        ink.line(
            egui::pos2(rect.left(), y),
            egui::pos2(rect.right(), y),
            0.55,
        );
        let mut x = rect.left();
        for (i, &share) in columns.iter().enumerate() {
            let width = share * rect.width();
            if heading.is_none() {
                ink.line(egui::pos2(x, y), egui::pos2(x, y + row_height), 0.55);
            }
            if let Some(text) = row.get(i) {
                overflow |= !fit_text(
                    ink,
                    egui::pos2(x + 3., y + row_height * 0.5),
                    text,
                    9.5,
                    width - 6.,
                );
            }
            x += width;
        }
        if heading.is_none() {
            ink.line(egui::pos2(x, y), egui::pos2(x, y + row_height), 0.55);
        }
        y += row_height;
    }
    let y = y.min(rect.bottom() - 0.4);
    ink.line(
        egui::pos2(rect.left(), y),
        egui::pos2(rect.right(), y),
        0.55,
    );
    if overflow {
        if let Some(h) = heading {
            appendix.push(h.into());
        }
        appendix.extend(rows.iter().map(|r| r.join("   ·   ")));
    }
}

fn notes(
    ink: &mut Ink,
    rect: Rect,
    heading: Option<&str>,
    lines: &[String],
    appendix: &mut Vec<String>,
) {
    let mut y = rect.top() + 7.;
    if let Some(title) = heading {
        fit_text(
            ink,
            egui::pos2(rect.left() + 4., y),
            &title.to_uppercase(),
            10.,
            rect.width() - 8.,
        );
        y += 16.;
    }
    let width = (rect.width() - 8.).max(6.) as f64;
    for text in lines {
        for line in text.split('\n') {
            let mut remaining = line;
            loop {
                let mut end = 0;
                let mut last_space = 0;
                let mut used = 0.;
                for (i, ch) in remaining.char_indices() {
                    used += crate::pdf_header::paper_width(ch.encode_utf8(&mut [0; 4]), 10.);
                    if used > width && i > 0 {
                        if last_space > 0 {
                            end = last_space;
                        }
                        break;
                    }
                    end = i + ch.len_utf8();
                    if ch.is_whitespace() {
                        last_space = end;
                    }
                }
                if y + 5. > rect.bottom() {
                    if let Some(h) = heading {
                        appendix.push(h.into());
                    }
                    appendix.extend_from_slice(lines);
                    return;
                }
                ink.label(
                    egui::pos2(rect.left() + 4., y),
                    remaining[..end].trim_end(),
                    10.,
                    false,
                );
                y += 12.;
                remaining = remaining[end..].trim_start();
                if remaining.is_empty() {
                    break;
                }
            }
        }
    }
}

pub(super) fn dimension(
    ink: &mut Ink,
    rect: Rect,
    [a, b]: [Pos2; 2],
    text: &str,
    occupied: &[Rect],
    target: DrawingTarget,
    saved: Option<Vec2>,
) -> Label {
    let mid = a.lerp(b, 0.5);
    let dir = (b - a).normalized();
    let mut normal = egui::vec2(-dir.y, dir.x);
    if normal.dot(mid - rect.center()) < 0. {
        normal = -normal;
    }
    let size = egui::vec2(crate::pdf_header::paper_width(text, 9.) as f32 + 5., 12.);
    let spacing = 7. + size.x * 0.5 * normal.x.abs();
    let safe = rect.shrink2((size * 0.5).min(rect.size() * 0.49));
    let mut offset = normal * 11.;
    let mut label = safe.clamp(mid + offset + normal * spacing);
    if let Some(saved) = saved {
        // Stay on the edge normal, even after the view changes aspect ratio.
        // Crossing the edge swaps sides. Keep ticks and text inside the frame.
        let distance = saved.dot(normal);
        let n = if distance < 0. { -normal } else { normal };
        let mut limit = distance.abs().max(4.);
        for axis in 0..2 {
            let d = n[axis];
            if d.abs() > 1e-6 {
                let room = if d > 0. {
                    rect.max[axis] - a[axis].max(b[axis])
                } else {
                    a[axis].min(b[axis]) - rect.min[axis]
                };
                limit = limit.min((room - 3.) / d.abs());
            }
        }
        offset = n * limit.max(4.);
        label = safe.clamp(mid + offset + n * spacing);
    } else {
        for distance in [11_f32, 24., -24., 37., -37., 50., -50.] {
            let pos = mid + normal * (distance + distance.signum() * spacing);
            let bounds = Rect::from_center_size(pos, size);
            if rect.contains_rect(bounds) && !occupied.iter().any(|r| r.intersects(bounds)) {
                label = pos;
                offset = normal * distance;
                break;
            }
        }
    }
    let bounds = Rect::from_center_size(label, size);
    let tick = (dir + normal) * 2.;
    for p in [a, b] {
        ink.line(
            p + offset.normalized() * 2.,
            p + offset + offset.normalized() * 3.,
            0.5,
        );
        ink.line(p + offset - tick, p + offset + tick, 0.8);
    }
    ink.line(a + offset, b + offset, 0.65);
    ink.label(label, text, 9., true);
    Label {
        id: LabelId::Printed(target),
        bounds,
        line: Some([a + offset, b + offset]),
        position: offset,
    }
}

const BALLOON_RADIUS: f32 = 8.;

impl PlacedView {
    /// Distribute new balloons once, when the menu action is invoked. Prefer
    /// short leaders in the free margins, reserving the view title and labels.
    pub fn missing_part_positions(&self, rect: Rect) -> Vec<(DrawingTarget, Vec2)> {
        let mut area = rect.shrink((BALLOON_RADIUS + 2.).min(rect.size().min_elem() * 0.45));
        area.min.y += 14_f32.min(area.height() * 0.25);
        let model = Rect::from_center_size(self.origin, self.projection.span * self.factor)
            .expand(BALLOON_RADIUS + 3.);
        let pitch = BALLOON_RADIUS * 2. + 6.;
        let cols = (area.width() / pitch) as usize + 1;
        let rows = ((area.height() / pitch) as usize + 1).max(self.parts.len().div_ceil(cols));
        let fraction = |i: usize, count: usize| {
            if count == 1 {
                0.5
            } else {
                i as f32 / (count - 1) as f32
            }
        };
        let mut slots = Vec::with_capacity(cols * rows);
        for row in 0..rows {
            for col in 0..cols {
                let center = area.lerp_inside(egui::vec2(fraction(col, cols), fraction(row, rows)));
                let busy = self
                    .labels
                    .iter()
                    .any(|l| l.bounds.expand(BALLOON_RADIUS + 2.).contains(center));
                slots.push((busy, model.contains(center), center));
            }
        }
        let mut positions = Vec::new();
        for part in &self.parts {
            if self.printed_parts.contains(&part.anchor.owner) {
                continue;
            }
            // There is at least one slot per part, even on crowded views.
            let best = slots
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| {
                        a.2.distance_sq(part.point)
                            .total_cmp(&b.2.distance_sq(part.point))
                    })
                })
                .unwrap()
                .0;
            let (_, _, center) = slots.swap_remove(best);
            positions.push((part.target, (center - rect.min) / rect.size()));
        }
        positions
    }

    pub fn part_label(&self, ink: &mut Ink, rect: Rect, part: &PartChoice, center: Pos2) -> Label {
        self.indicator(
            ink,
            rect,
            part.target,
            part.number,
            part.point,
            center,
            Some(&part.anchor),
        )
    }

    pub fn face_label(
        &self,
        ink: &mut Ink,
        rect: Rect,
        part: &PartChoice,
        face: u64,
        center: Pos2,
    ) -> Option<Label> {
        let anchor = self.projection.face_anchor(face, part.number - 1)?;
        let point = self.origin + pv(anchor.projected.truncate()) * self.factor;
        Some(self.indicator(
            ink,
            rect,
            part.target,
            part.number,
            point,
            center,
            Some(&anchor),
        ))
    }

    fn indicator(
        &self,
        ink: &mut Ink,
        rect: Rect,
        target: DrawingTarget,
        number: usize,
        anchor: Pos2,
        center: Pos2,
        part: Option<&projection::PartAnchor>,
    ) -> Label {
        let radius = BALLOON_RADIUS;
        let center = rect
            .shrink((radius + 1.).min(rect.size().min_elem() * 0.49))
            .clamp(center);
        let start = ink.start_target();
        ink.color(INDICATOR_INK);
        if anchor.distance(center) > radius {
            let unit = (anchor - center).normalized();
            let end = center + unit * radius;
            let hidden = part.map_or_else(Vec::new, |part| {
                self.projection
                    .hidden_leader_ranges(part, dv(end - anchor) / f64::from(self.factor))
            });
            ink.leader(anchor, end, &hidden);
        }
        for i in 0..24 {
            let p = |j| center + Vec2::angled(j as f32 * std::f32::consts::TAU / 24.) * radius;
            ink.line(p(i), p(i + 1), 0.8);
        }
        ink.label(center, number.to_string(), 9., true);
        ink.color(ANNOTATION_INK);
        ink.end_target(start, LabelId::Printed(target));
        Label {
            id: LabelId::Printed(target),
            bounds: Rect::from_center_size(center, Vec2::splat(2. * radius)),
            line: None,
            position: center - rect.min,
        }
    }
}

fn extras(
    ink: &mut Ink,
    source: &Source,
    camera: &Camera,
    rect: Rect,
    cut: Option<(usize, f64)>,
    orientation: u8,
    placed: &mut PlacedView,
    drawn: &mut BTreeSet<usize>,
    placements: &BTreeMap<DrawingTarget, (Vec2, Option<u64>)>,
    hidden: &BTreeSet<DrawingTarget>,
) {
    let model = &source.doc.model;
    let units = source.key.units;
    let project = |p| camera.project(p, dv(rect.size())).map(|v| rect.min + pv(v));
    // The BOM supplies the current number. Only explicit placements print,
    // keyed by the row's representative object, view and orientation.
    for (i, (part, anchor)) in source
        .parts
        .iter()
        .zip(&placed.projection.part_anchors)
        .enumerate()
    {
        let object = source
            .entities
            .parent(part.faces[0])
            .unwrap_or(part.faces[0]);
        let target = DrawingTarget::Part(object);
        let placement = placements.get(&target);
        // A replacement face or changed grouping must never attach a number to an unrelated part.
        let Some(anchor) = placement
            .and_then(|p| p.1)
            .and_then(|face| placed.projection.face_anchor(face, i))
            .or(*anchor)
        else {
            continue;
        };
        let Some(point) = project(anchor.point) else {
            continue;
        };
        let number = i + 1;
        let choice = PartChoice {
            target,
            number,
            title: format!("{number}. {}", part.name),
            anchor,
            point,
        };
        if let Some((offset, _)) = placement
            && !hidden.contains(&target)
        {
            let label = placed.part_label(ink, rect, &choice, rect.min + *offset);
            placed.labels.push(label);
            placed.printed_parts.insert(anchor.owner);
            if anchor.behind {
                placed.concealed_parts.insert(anchor.owner);
            }
        }
        placed.parts.push(choice);
    }
    // Machining references correspond to rows in the operations table.
    let mut occupied = Vec::new();
    let mut indicator = |target, point, number: usize| {
        let anchor = project(point)?;
        let automatic = indicator_position(rect, anchor, &occupied);
        if let Some(center) = automatic {
            occupied.push(center);
        }
        let center = placements
            .get(&target)
            .map(|p| rect.min + p.0)
            .or(automatic)?;
        if !hidden.contains(&target) {
            let label = placed.indicator(ink, rect, target, number, anchor, center, None);
            placed.labels.push(label);
        }
        Some(())
    };
    if orientation != 7 && orientation != 8 {
        let facing = camera.right().cross(camera.up());
        for (target, number, point, normal) in source.details.machining.locations() {
            if !drawn.contains(&number)
                && normal.is_none_or(|n| n.dot(facing) > 0.1)
                && indicator(target, point, number).is_some()
            {
                drawn.insert(number);
            }
        }
        if let Some((axis, offset)) = cut
            && let Some((mut a, mut b)) = source.bounds
            && facing[axis].abs() < 0.01
        {
            a[axis] = offset;
            b[axis] = offset;
            if let (Some(a), Some(b)) = (project(a), project(b)) {
                for i in (0..24).step_by(2) {
                    ink.line(
                        a.lerp(b, i as f32 / 24.),
                        a.lerp(b, (i + 1) as f32 / 24.),
                        0.8,
                    );
                }
                ink.label(a, "A", 10., true);
                ink.label(b, "A", 10., true);
            }
        }
    }
    for d in model
        .dimensions
        .values()
        .filter(|d| !source.entities.get(d.id).hidden)
    {
        for (a, b) in d.segments(model) {
            if let (Some(a), Some(b)) = (project(a), project(b)) {
                ink.line(a, b, 0.6);
            }
        }
        if let Some(p) = project(d.label_position(model)) {
            let text = d.angle(model).map_or_else(
                || units.format_length(d.length(model)),
                |v| units.format_angle(v),
            );
            ink.label(p, text, 9., true);
        }
    }
    for t in model
        .texts
        .values()
        .filter(|t| !source.entities.get(t.id).hidden)
    {
        if let [Some(a), Some(b)] = t.layout(model).map(project) {
            ink.line(a, b, 0.6);
            for (i, line) in t.text.lines().enumerate() {
                ink.label(b + egui::vec2(2., i as f32 * 11.), line, 9., false);
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn drawings_portrait_schedule_keeps_full_measurements() {
        let rows = vec![
            vec!["Item", "Parts", "QTY", "Dimensions", "Materials"],
            vec![
                "4",
                "P004 · Roof",
                "1",
                "0.240 m × 0.160 m × 0.018 m",
                "Dark-stained cedar",
            ],
        ]
        .into_iter()
        .map(|row| row.into_iter().map(String::from).collect())
        .collect::<Vec<_>>();
        let rect = Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(9. * grid_step(10.), 2. * grid_step(10.)),
        );
        let mut ink = Ink::default();
        let mut appendix = Vec::new();
        table(
            &mut ink,
            rect,
            Some("Bill of materials"),
            &rows,
            &schedule_columns(&rows, rect.width()),
            &mut appendix,
        );
        assert!(appendix.is_empty());
        let info = DrawingSheetInfo::for_sheet(&assembly_set(), 0, &Model::default());
        let title = Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(8. * grid_step(10.), 2. * grid_step(10.)),
        );
        title_block(
            &mut ink,
            title,
            &info,
            "Birdhouse",
            Default::default(),
            None,
        );
        let mut pdf = String::new();
        ink.write_pdf(&mut pdf, 0., f64::from(rect.height()), 1.);
        assert!(pdf.contains("0.4000 l S"));
        assert!(pdf.contains("Dark-stained cedar"));
        assert!(pdf.contains(tr!("drawings.see_view_scales")));
    }

    #[test]
    fn drawings_automatic_footer_shares_the_bottom_and_gives_unused_height_to_views() {
        for paper in Paper::ALL {
            for landscape in [false, true] {
                let prefs = Preferences {
                    paper,
                    landscape,
                    ..Default::default()
                };
                let size = body_size(&settings(&DrawingSheet::default(), &prefs), "Test");
                for mm in [1., 7., 10., 50.] {
                    let step = grid_step(mm);
                    for count in [0, 1, 5, 100] {
                        let mut blocks = vec![DrawingBlock {
                            id: 1,
                            frame: [0.; 4],
                            content: DrawingContent::View {
                                orientation: 1,
                                scale: None,
                                back_edges: None,
                                dimensions: Default::default(),
                            },
                        }];
                        if count > 0 {
                            blocks.push(DrawingBlock {
                                id: 10,
                                frame: [0.; 4],
                                content: DrawingContent::Parts,
                            });
                        }
                        blocks.push(DrawingBlock {
                            id: 12,
                            frame: [0.; 4],
                            content: DrawingContent::Title,
                        });
                        align_template(&mut blocks, 1, landscape, size, step, count);
                        let view = frame(&blocks[0], size);
                        let title = frame(blocks.last().unwrap(), size);
                        assert!((size.x - title.right()).abs() < step + 0.01);
                        assert!(title.right() <= size.x + 0.01);
                        assert!((size.y - title.bottom()).abs() < step + 0.01);
                        assert!(title.top() + 0.01 >= view.bottom());
                        let min = if title.width() < TITLE_WIDTH - 0.01 {
                            2. * TITLE_HEIGHT
                        } else {
                            TITLE_HEIGHT
                        };
                        assert!(title.height() >= min - 0.01 && title.height() < min + step + 0.01);
                        if count == 0 {
                            assert!((view.bottom() - title.top()).abs() < 0.01);
                            continue;
                        }
                        let parts = frame(&blocks[1], size);
                        assert!(parts.left().abs() < 0.01 && parts.right() < title.left());
                        assert!((parts.bottom() - title.bottom()).abs() < 0.01);
                        assert!((view.bottom() - parts.top().min(title.top())).abs() < 0.01);
                        let min = TABLE_HEADING + MIN_ROW * (1. + count as f32);
                        assert!(parts.height() < min + step + 0.01);
                        if count <= 5 {
                            assert!(parts.height() >= min - 0.01);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn drawings_templates_blank_and_exploded_produce_vector_pdf() {
        let mut doc =
            project_files::decode(include_bytes!("../../../assets/start/bookshelf.bup")).unwrap();
        doc.name = "Bookshelf".into();
        let part = doc
            .model
            .objects
            .values()
            .find(|o| {
                !doc.model.is_hidden(o.id)
                    && o.entities.iter().any(|id| doc.model.faces.contains_key(id))
            })
            .unwrap()
            .id;
        let set = DrawingSet {
            sheets: vec![
                DrawingSheet::default(),
                DrawingSheet {
                    exploded: true,
                    views: [false, false, false, true],
                    dimensions: false,
                    assembly_sequence:
                        "Fit shelves between sides.\nCheck diagonals before fastening.".into(),
                    ..Default::default()
                },
                DrawingSheet {
                    object: Some(part),
                    title: "  Side panel  ".into(),
                    section: Some(Default::default()),
                    ..Default::default()
                },
                DrawingSheet {
                    blank: true,
                    included: false,
                    views: [false; 4],
                    blocks: Some(vec![]),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        doc.drawings = set;
        let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
        let prefs = Preferences::default();
        let mut source = None;
        let mut pages = vec![];
        let mut captions = vec![];
        for (index, sheet) in doc.drawings.sheets.iter().enumerate() {
            let settings = settings(sheet, &prefs);
            Source::update(
                &mut source,
                &scene,
                &doc.drawings,
                index,
                doc.display.units,
                1,
                false,
            )
            .unwrap();
            let page = Page::build(
                source.as_mut().unwrap(),
                &scene,
                &doc.drawings,
                index,
                &settings,
                false,
            );
            assert_eq!(page.issue, None, "sheet {index}");
            let name = ["Assembly", "Exploded view", "Side panel", "Blank sheet"][index];
            assert_eq!(page.header_title, format!("{name} · Bookshelf"));
            if sheet.exploded {
                assert_eq!(page.size, body_size(&settings, &doc.name));
                let long = sheet_heading(&doc.name, &"Exploded view ".repeat(6));
                assert!(body_size(&settings, &long).y < page.size.y);
            }
            for layer in &page.layers {
                for edge in [
                    layer.rect.left(),
                    layer.rect.right(),
                    layer.rect.top(),
                    layer.rect.bottom(),
                ] {
                    let cells = edge / prefs.grid_step();
                    assert!(
                        (cells - cells.round()).abs() < 0.0001,
                        "sheet {index}, edge {edge}"
                    );
                }
            }
            if sheet.blank {
                assert!(page.blocks.is_empty() && page.layers.is_empty());
                continue;
            }
            let body = Rect::from_min_size(Pos2::ZERO, page.size);
            assert!(
                page.layers
                    .iter()
                    .all(|l| body.expand(0.001).contains_rect(l.rect))
            );
            assert!(
                page.blocks
                    .iter()
                    .any(|b| matches!(b.content, DrawingContent::Parts))
            );
            assert!(
                page.blocks
                    .iter()
                    .any(|b| matches!(b.content, DrawingContent::Title))
            );
            let parts = page.layers[page
                .blocks
                .iter()
                .position(|b| matches!(b.content, DrawingContent::Parts))
                .unwrap()]
            .rect;
            let title_rect = page.layers[page
                .blocks
                .iter()
                .position(|b| matches!(b.content, DrawingContent::Title))
                .unwrap()]
            .rect;
            assert!(parts.right() < title_rect.left());
            assert!((parts.bottom() - title_rect.bottom()).abs() < 0.01);
            for (block, layer) in page.blocks.iter().zip(&page.layers) {
                if !matches!(block.content, DrawingContent::Parts | DrawingContent::Title) {
                    assert!(layer.rect.bottom() <= parts.top().min(title_rect.top()) + 0.01);
                }
            }
            if sheet.exploded {
                assert!(
                    page.blocks
                        .iter()
                        .any(|b| matches!(b.content, DrawingContent::Sequence))
                );
            } else {
                assert!(
                    page.layers
                        .iter()
                        .filter_map(|layer| layer.view.as_ref())
                        .all(|v| v.dimensions.is_empty() && v.printed_parts.is_empty())
                );
            }
            let mut sheet_pages =
                page.into_pdf_pages(settings.paper_mm(), title(sheet, &doc.model));
            pages.push(sheet_pages.next().unwrap());
            captions.push(caption(
                sheet,
                &doc.model,
                &doc.drawings,
                index + 1,
                3,
                scene.geometry.quantity(sheet),
            ));
            for extra in sheet_pages {
                captions.push("Continuation".to_owned());
                pages.push(extra);
            }
        }
        let count = pages.len();
        let pdf = screenshots::pdf_book(
            settings(&doc.drawings.sheets[0], &prefs).paper_mm(),
            pages,
            &doc.name,
            tr!("app.main_section.drawings"),
            &captions,
        );
        let text = String::from_utf8_lossy(&pdf);
        assert_eq!(text.matches("/Logo Do").count(), count);
        assert!(text.contains(r"(Assembly \267 Bookshelf) Tj"));
        assert!(text.contains(r"(Exploded view \267 Bookshelf) Tj"));
        assert!(text.contains(r"(Side panel \267 Bookshelf) Tj"));
        assert!(!text.contains(r"(Blank sheet \267 Bookshelf) Tj"));
        assert_eq!(text.matches("/Subtype /Image").count(), 1);
        assert!(!text.contains("/View Do"));
        assert!(text.contains("Check diagonals") && text.matches(" l S").count() > 100);
        if let Some(dir) = std::env::var_os("BENCHUP_PDF_QA_DIR") {
            std::fs::write(std::path::Path::new(&dir).join("templates.pdf"), pdf).unwrap();
        }
    }

    #[test]
    fn drawings_redraw_when_smooth_curves_change() {
        let mut model = Model::default();
        let ring: Vec<_> = (0..24)
            .map(|i| {
                let angle = f64::from(i) / 24. * std::f64::consts::TAU;
                DVec3::new(angle.cos(), angle.sin(), 0.) * 0.1
            })
            .collect();
        for i in 0..24 {
            model.add_edge(ring[i], ring[(i + 1) % 24]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        model.push_pull(face, 1.).unwrap();
        let set = DrawingSet { sheets: vec![DrawingSheet::default()], ..Default::default() };
        let settings = settings(&set.sheets[0], &Preferences::default());
        let mut source = None;
        // The same revision and the same cache, as when the setting is switched with a sheet open.
        let mut lines = |smooth_curves| {
            let display = benchup_core::DisplaySettings { smooth_curves, ..Default::default() };
            let scene = Scene::new("Post".into(), display, model.clone());
            Source::update(&mut source, &scene, &set, 0, Default::default(), 1, false).unwrap();
            let page = Page::build(source.as_mut().unwrap(), &scene, &set, 0, &settings, false);
            page.layers.iter().filter_map(|l| l.view.as_ref()).flat_map(|v| v.strokes().map(|p| p.segments.len()).collect::<Vec<_>>()).sum::<usize>()
        };
        let smooth = lines(true);
        assert!(lines(false) > smooth + 20);
        assert_eq!(lines(true), smooth);
    }
}
