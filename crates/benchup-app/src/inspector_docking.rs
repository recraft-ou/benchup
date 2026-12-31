//! Persistent, nested split areas for sidebar sections. A center drop joins
//! the hovered stack; a drop within 15 points inside an edge splits that area.
//!
//! Every stage shares this docking. Design docks [`InspectorSection`]s; another
//! stage implements [`DockSection`] for its own section type and keeps its own
//! [`SidebarLayout`], so its sections, drag payloads, and saved layout never mix
//! with Design's.
use benchup_core::tr;
use super::*;

const SNAP_RANGE: f32 = 15.;
const DIVIDER: f32 = 6.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) enum InspectorSide {
    Left,
    Right,
}

impl InspectorSide {
    fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// A section that can be reordered, collapsed, moved between sidebars, and split
/// into its own area. Each stage has its own section type.
pub(in super::super) trait DockSection:
    Copy
    + Eq
    + std::fmt::Debug
    + Send
    + Sync
    + serde::Serialize
    + serde::de::DeserializeOwned
    + 'static
{
    /// Runtime context for showing or hiding sections without changing their saved layout.
    type Visibility: Copy + Default;
    /// Every section, in its default order.
    const SECTIONS: &'static [Self];
    /// Distinguishes this stage's dividers and areas from other stages'.
    const ID_SALT: &'static str;

    /// A dense index, unique within this section type.
    fn index(self) -> usize;
    /// The disclosure key. It must be unique across the app and must not depend on
    /// the title, the section order, or the layout.
    fn key(self) -> &'static str;
    fn title(self) -> &'static str;
    fn default_open(self) -> bool;
    /// Where the section starts, and where it is added to older saved layouts.
    fn default_side(self) -> InspectorSide;
    /// A newly introduced companion may precede its list in the same pane.
    fn initial_before(self) -> Option<Self> { None }
    /// The saved scroll position key of a sidebar's first area.
    fn scroll_key(side: InspectorSide) -> &'static str;
    fn visible(self, _visibility: Self::Visibility) -> bool {
        true
    }
    /// A temporarily hidden stage panel can release its drop strip until a drag starts.
    fn reserve_empty_side(_visibility: Self::Visibility) -> bool {
        true
    }
    fn fills_pane(self) -> bool {
        true
    }
    fn header_action(self) -> InspectorHeaderAction {
        InspectorHeaderAction::None
    }
    fn compact(self) -> bool {
        false
    }
    /// Optional sentence-case heading for a list or the current entity.
    fn heading_size(self) -> Option<f32> {
        None
    }
    fn header_divider(self, count: Option<usize>) -> bool {
        self.compact() && count.is_some()
    }
    /// Whether the body spans the full width, for lists that draw their own rows.
    fn flush_body(self) -> bool {
        false
    }
}

/// Draws the contents of a stage's sections. The docking draws the header, the
/// disclosure, and the drag and drop around them.
pub(in super::super) trait SectionContents<S: DockSection> {
    /// `fill_pane` is set when the section is alone in its area and fills it.
    fn section_contents(&mut self, ui: &mut egui::Ui, section: S, fill_pane: bool);

    fn stage_visibility(&self) -> S::Visibility { Default::default() }

    fn stage_sidebars_open(&self) -> bool {
        true
    }

    /// When a contextual section is alone, let its empty state occupy the
    /// pane without changing the saved disclosure or the dock layout.
    fn pane_placeholder(&self, _section: S) -> Option<crate::empty_state::EmptyState<'static>> {
        None
    }

    /// A section with fixed controls can own the scroll area when it has a
    /// pane to itself. Stacks and drag previews retain normal dock scrolling.
    fn scrolls_own_body(&self, _section: S, _size: Vec2) -> bool { false }

    fn sidebar_list(&self, _section: S) -> Option<SidebarList<Self>> { None }

    /// A selected entity can supply the section heading without a second title row.
    fn context_title(&self, _section: S) -> Option<String> { None }
    /// A list pinned below the scrollable dock uses its original disclosure and search.
    fn footer_list(&self, _side: InspectorSide) -> Option<S> { None }

    /// A fixed footer keeps its sidebar available even when every section moves away.
    fn has_footer(&self, _side: InspectorSide) -> bool { false }

    fn section_footer(&mut self, _ui: &mut egui::Ui, _side: InspectorSide) {}

    fn section_count(&self, _section: S) -> Option<usize> {
        None
    }

    fn section_header_note(&mut self, _ctx: &egui::Context, _section: S) -> Option<String> {
        None
    }

    /// Draws the control reserved by [`DockSection::header_action`].
    fn section_header_action(&mut self, _ui: &mut egui::Ui, _section: S, _rect: Rect) {}

    /// Whether the section asked to be scrolled into view this frame.
    fn take_scroll_request(&mut self, _section: S) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum DockLayout<S> {
    Stack {
        id: u64,
        sections: Vec<S>,
    },
    Split {
        id: u64,
        horizontal: bool,
        ratio: f32,
        first: Box<Self>,
        second: Box<Self>,
    },
}

/// The saved layout of a stage's two sidebars. Older preferences without it, or
/// without one side, restore the stage's default layout.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, bound(deserialize = "S: serde::Deserialize<'de>"))]
pub(in super::super) struct SidebarDocking<S> {
    left: Option<DockLayout<S>>,
    right: Option<DockLayout<S>>,
}

impl<S> Default for SidebarDocking<S> {
    fn default() -> Self {
        Self {
            left: None,
            right: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
    Center,
}

#[derive(Clone)]
struct Pane<S> {
    id: u64,
    rect: Rect,
    sections: Vec<S>,
}

#[derive(Clone, Copy)]
struct DropTarget {
    pane: u64,
    side: Side,
    index: usize,
    preview: Rect,
}

// The inner edge band splits the area; the remaining interior joins the stack.
// At corners the closest edge wins. Drops outside the area cancel docking.
fn drop_target(rect: Rect, pointer: Pos2) -> Option<(Side, Rect)> {
    if !rect.contains(pointer) {
        return None;
    }
    let distances = [
        (pointer.y - rect.top(), Side::Top),
        (rect.right() - pointer.x, Side::Right),
        (rect.bottom() - pointer.y, Side::Bottom),
        (pointer.x - rect.left(), Side::Left),
    ];
    let Some((_, side)) = distances
        .into_iter()
        .filter(|(distance, _)| *distance <= SNAP_RANGE)
        .min_by(|a, b| a.0.total_cmp(&b.0))
    else {
        return Some((Side::Center, rect));
    };
    let mut preview = rect;
    match side {
        Side::Top => preview.max.y = rect.center().y - DIVIDER * 0.5,
        Side::Right => preview.min.x = rect.center().x + DIVIDER * 0.5,
        Side::Bottom => preview.min.y = rect.center().y + DIVIDER * 0.5,
        Side::Left => preview.max.x = rect.center().x - DIVIDER * 0.5,
        Side::Center => {}
    }
    Some((side, preview))
}

fn find_drop_target<S>(panes: &[Pane<S>], pointer: Pos2) -> Option<DropTarget> {
    panes.iter().find_map(|pane| {
        drop_target(pane.rect, pointer).map(|(side, preview)| DropTarget {
            pane: pane.id,
            side: if pane.sections.is_empty() {
                Side::Center
            } else {
                side
            },
            index: 0,
            preview: if pane.sections.is_empty() {
                pane.rect
            } else {
                preview
            },
        })
    })
}

impl<S: DockSection> DockLayout<S> {
    fn stack(order: &[S]) -> Self {
        Self::Stack {
            id: 0,
            sections: order.to_vec(),
        }
    }

    fn stack_mut(&mut self, pane: u64) -> Option<&mut Self> {
        match self {
            Self::Stack { id, .. } if *id == pane => Some(self),
            Self::Split { first, second, .. } => {
                first.stack_mut(pane).or_else(|| second.stack_mut(pane))
            }
            _ => None,
        }
    }

    fn pane_for(&self, section: S) -> Option<u64> {
        match self {
            Self::Stack { id, sections } if sections.contains(&section) => Some(*id),
            Self::Split { first, second, .. } => {
                first.pane_for(section).or_else(|| second.pane_for(section))
            }
            _ => None,
        }
    }

    fn sections(&self, order: &mut Vec<S>) {
        match self {
            Self::Stack { sections, .. } => order.extend(sections),
            Self::Split { first, second, .. } => {
                first.sections(order);
                second.sections(order);
            }
        }
    }

    fn has_visible_sections(&self, visibility: S::Visibility) -> bool {
        match self {
            Self::Stack { sections, .. } => sections.iter().any(|s| s.visible(visibility)),
            Self::Split { first, second, .. } => {
                first.has_visible_sections(visibility) || second.has_visible_sections(visibility)
            }
        }
    }

    fn oldest_stack_id(&self) -> u64 {
        match self {
            Self::Stack { id, .. } => *id,
            Self::Split { first, second, .. } => {
                first.oldest_stack_id().min(second.oldest_stack_id())
            }
        }
    }

    fn merge_split(&mut self, split: u64) {
        let Self::Split {
            id, first, second, ..
        } = self
        else {
            return;
        };
        if *id == split {
            let mut sections = Vec::new();
            self.sections(&mut sections);
            // Retain the original stack's identity and its scroll preference.
            *self = Self::Stack {
                id: self.oldest_stack_id(),
                sections,
            };
        } else {
            first.merge_split(split);
            second.merge_split(split);
        }
    }

    fn remove(&mut self, section: S) {
        match self {
            Self::Stack { sections, .. } => sections.retain(|s| *s != section),
            Self::Split { first, second, .. } => {
                first.remove(section);
                second.remove(section);
                if matches!(first.as_ref(), Self::Stack { sections, .. } if sections.is_empty()) {
                    *self = *second.clone();
                } else if matches!(second.as_ref(), Self::Stack { sections, .. } if sections.is_empty())
                {
                    *self = *first.clone();
                }
            }
        }
    }

    fn next_id(&self) -> u64 {
        match self {
            Self::Stack { id, .. } => id + 1,
            Self::Split {
                id, first, second, ..
            } => (id + 1).max(first.next_id()).max(second.next_id()),
        }
    }

    // Reject ambiguous IDs/duplicates, empty branches, bad ratios and excessive
    // nesting. Missing sections are valid older data and get appended below.
    fn valid(&self, depth: usize, ids: &mut BTreeSet<u64>, seen: &mut Vec<S>) -> bool {
        if depth >= S::SECTIONS.len() {
            return false;
        }
        match self {
            Self::Stack { id, sections } => {
                *id < u64::MAX - 2
                    && ids.insert(*id)
                    && (depth == 0 || !sections.is_empty())
                    && sections.iter().all(|s| {
                        if seen.contains(s) {
                            false
                        } else {
                            seen.push(*s);
                            true
                        }
                    })
            }
            Self::Split {
                id,
                ratio,
                first,
                second,
                ..
            } => {
                *id < u64::MAX - 2
                    && ids.insert(*id)
                    && ratio.is_finite()
                    && (0.1..=0.9).contains(ratio)
                    && first.valid(depth + 1, ids, seen)
                    && second.valid(depth + 1, ids, seen)
            }
        }
    }

    fn append(&mut self, missing: &[S]) {
        match self {
            Self::Stack { sections, .. } => sections.extend_from_slice(missing),
            Self::Split { second, .. } => second.append(missing),
        }
    }

    fn dock(&mut self, section: S, pane: u64, side: Side, index: usize) -> bool {
        let next_id = self.next_id();
        let Some(Self::Stack { sections, .. }) = self.stack_mut(pane) else {
            return false;
        };
        if sections.as_slice() == [section] {
            return false;
        }
        let side = if sections.is_empty() {
            Side::Center
        } else {
            side
        };
        // Keep the destination's ID alive when the empty source is collapsed.
        self.remove(section);
        let Some(target) = self.stack_mut(pane) else {
            return false;
        };
        if side == Side::Center {
            if let Self::Stack { sections, .. } = target {
                sections.insert(index.min(sections.len()), section);
            }
        } else {
            let fresh = Self::Stack {
                id: next_id,
                sections: vec![section],
            };
            let original = target.clone();
            let (first, second) = if matches!(side, Side::Top | Side::Left) {
                (fresh, original)
            } else {
                (original, fresh)
            };
            *target = Self::Split {
                id: next_id + 1,
                horizontal: matches!(side, Side::Left | Side::Right),
                ratio: 0.5,
                first: Box::new(first),
                second: Box::new(second),
            };
        }
        true
    }

    fn panes(
        &mut self,
        ui: &mut egui::Ui,
        side: InspectorSide,
        rect: Rect,
        panes: &mut Vec<Pane<S>>,
        dragging: bool,
        visibility: S::Visibility,
    ) -> Option<u64> {
        match self {
            Self::Stack { id, sections } => {
                panes.push(Pane {
                    id: *id,
                    rect,
                    sections: sections
                        .iter()
                        .copied()
                        .filter(|s| s.visible(visibility))
                        .collect(),
                });
                None
            }
            Self::Split {
                id,
                horizontal,
                ratio,
                first,
                second,
            } => {
                if !first.has_visible_sections(visibility) {
                    return second.panes(ui, side, rect, panes, dragging, visibility);
                }
                if !second.has_visible_sections(visibility) {
                    return first.panes(ui, side, rect, panes, dragging, visibility);
                }
                let span = if *horizontal {
                    rect.width()
                } else {
                    rect.height()
                };
                let divider_width = DIVIDER.min(span.max(0.));
                let available = (span - divider_width).max(0.);
                let offset = available * *ratio;
                let (a, divider, b) = if *horizontal {
                    let x = rect.left() + offset;
                    (
                        Rect::from_min_max(rect.min, egui::pos2(x, rect.bottom())),
                        Rect::from_min_max(
                            egui::pos2(x, rect.top()),
                            egui::pos2(x + divider_width, rect.bottom()),
                        ),
                        Rect::from_min_max(egui::pos2(x + divider_width, rect.top()), rect.max),
                    )
                } else {
                    let y = rect.top() + offset;
                    (
                        Rect::from_min_max(rect.min, egui::pos2(rect.right(), y)),
                        Rect::from_min_max(
                            egui::pos2(rect.left(), y),
                            egui::pos2(rect.right(), y + divider_width),
                        ),
                        Rect::from_min_max(egui::pos2(rect.left(), y + divider_width), rect.max),
                    )
                };
                let response = ui.interact(
                    divider,
                    egui::Id::unique(("inspector_divider", S::ID_SALT, side, *id)),
                    Sense::click_and_drag(),
                );
                let merge = (!dragging && response.double_clicked()).then_some(*id);
                if !dragging && response.dragged() && available > 1. {
                    let delta = ui.input(|i| {
                        if *horizontal {
                            i.pointer.delta().x
                        } else {
                            i.pointer.delta().y
                        }
                    });
                    *ratio = (*ratio + delta / available).clamp(0.1, 0.9);
                }
                response
                    .on_hover_cursor(if *horizontal {
                        egui::CursorIcon::ResizeHorizontal
                    } else {
                        egui::CursorIcon::ResizeVertical
                    })
                    .on_hover_text(tr!("inspector_docking.divider_gestures"));
                ui.painter()
                    .rect_filled(divider, 2, Palette::for_ui(ui).border);
                let first_merge = first.panes(ui, side, a, panes, dragging, visibility);
                let second_merge = second.panes(ui, side, b, panes, dragging, visibility);
                merge.or(first_merge).or(second_merge)
            }
        }
    }
}

/// The two sidebars of one stage: which sections each holds, in which order and
/// areas, and the section being dragged.
pub(in super::super) struct SidebarLayout<S: DockSection> {
    pub(super) dock: Option<DockLayout<S>>,
    pub(super) left_dock: Option<DockLayout<S>>,
    heights: Vec<f32>,
    visibility: S::Visibility,
    drop_target: Option<(InspectorSide, DropTarget)>,
    drag: Option<InspectorDrag<S>>,
}

/// Design's sidebars.
pub(in super::super) type InspectorLayout = SidebarLayout<InspectorSection>;

impl<S: DockSection> Default for SidebarLayout<S> {
    fn default() -> Self {
        Self {
            dock: None,
            left_dock: None,
            heights: vec![0.; S::SECTIONS.len()],
            visibility: Default::default(),
            drop_target: None,
            drag: None,
        }
    }
}

#[derive(Clone, Copy)]
struct InspectorDrag<S> {
    section: S,
    grab_offset: Vec2,
    width: f32,
    fill_height: Option<f32>,
    insertion: Option<(InspectorSide, u64, usize)>,
    started_pass: u64,
}

impl InspectorLayout {
    pub(super) fn restore(
        right: Option<&DockLayout<InspectorSection>>,
        left: Option<&DockLayout<InspectorSection>>,
        order: &[InspectorSection; InspectorSection::COUNT],
    ) -> Self {
        let mut right = right.cloned().unwrap_or_else(|| DockLayout::stack(order));
        let mut left = match left {
            Some(saved) => saved.clone(),
            None => {
                // Preferences from the single-sidebar layout still own the right
                // sidebar's order and splits. Transfer only the Outliner.
                right.remove(InspectorSection::Outliner);
                DockLayout::stack(&[InspectorSection::Outliner])
            }
        };
        for section in InspectorSection::LEGACY {
            right.remove(section);
            left.remove(section);
        }
        let mut present = Vec::new();
        if !right.valid(0, &mut BTreeSet::new(), &mut present)
            || !left.valid(0, &mut BTreeSet::new(), &mut present)
        {
            right = DockLayout::stack(order);
            right.remove(InspectorSection::Outliner);
            left = DockLayout::stack(&[InspectorSection::Outliner]);
            return Self {
                dock: Some(right),
                left_dock: Some(left),
                ..Default::default()
            };
        }
        // Append new sections to the right without changing existing panes.
        let missing: Vec<_> = order
            .iter()
            .copied()
            .filter(|s| !present.contains(s))
            .collect();
        right.append(&missing);
        Self {
            dock: Some(right),
            left_dock: Some(left),
            ..Default::default()
        }
    }

    #[cfg(test)]
    pub(in super::super) fn right_only(order: &[InspectorSection]) -> Self {
        Self {
            dock: Some(DockLayout::stack(order)),
            left_dock: Some(DockLayout::stack(&[])),
            ..Default::default()
        }
    }

    pub(super) fn order(&self) -> [InspectorSection; InspectorSection::COUNT] {
        self.section_order()
            .try_into()
            .unwrap_or(InspectorSection::ALL)
    }
}

impl<S: DockSection> SidebarLayout<S> {
    /// Restores a stage's saved sidebars. Sections missing from older or partial
    /// data are appended to their default side; invalid data restores the defaults.
    pub(in super::super) fn restore_stage(saved: &SidebarDocking<S>) -> Self {
        let empty = || DockLayout::stack(&[]);
        let mut left = saved.left.clone().unwrap_or_else(empty);
        let mut right = saved.right.clone().unwrap_or_else(empty);
        let mut present = Vec::new();
        if !left.valid(0, &mut BTreeSet::new(), &mut present)
            || !right.valid(0, &mut BTreeSet::new(), &mut present)
        {
            (left, right, present) = (empty(), empty(), Vec::new());
        }
        for (side, dock) in [(InspectorSide::Left, &mut left), (InspectorSide::Right, &mut right)] {
            let missing: Vec<_> = S::SECTIONS
                .iter()
                .copied()
                .filter(|s| s.default_side() == side && !present.contains(s))
                .collect();
            for section in missing {
                if let Some(anchor) = section.initial_before()
                    && let Some(pane) = dock.pane_for(anchor)
                    && let Some(DockLayout::Stack { sections, .. }) = dock.stack_mut(pane)
                    && let Some(index) = sections.iter().position(|s| *s == anchor)
                {
                    sections.insert(index, section);
                } else {
                    dock.append(&[section]);
                }
            }
        }
        Self {
            dock: Some(right),
            left_dock: Some(left),
            ..Default::default()
        }
    }

    /// Restores the default layout the first time a stage shows its sidebars.
    pub(in super::super) fn ensure_restored(&mut self) {
        if self.dock.is_none() || self.left_dock.is_none() {
            *self = Self::restore_stage(&SidebarDocking::default());
        }
    }

    /// The layout to save in the preferences, including the default layout of a
    /// stage that has not been shown yet.
    pub(in super::super) fn saved(&self) -> SidebarDocking<S> {
        match (&self.left_dock, &self.dock) {
            (Some(left), Some(right)) => SidebarDocking {
                left: Some(left.clone()),
                right: Some(right.clone()),
            },
            _ => Self::restore_stage(&SidebarDocking::default()).saved(),
        }
    }

    fn dock_mut(&mut self, side: InspectorSide) -> &mut DockLayout<S> {
        match side {
            InspectorSide::Left => self.left_dock.as_mut(),
            InspectorSide::Right => self.dock.as_mut(),
        }
        .expect("inspector docks have been initialized")
    }

    pub(in super::super) fn is_empty(&self, side: InspectorSide) -> bool {
        let dock = match side {
            InspectorSide::Left => &self.left_dock,
            InspectorSide::Right => &self.dock,
        };
        dock.as_ref()
            .is_some_and(|dock| !dock.has_visible_sections(self.visibility))
    }

    pub(in super::super) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Every section, right sidebar first, in reading order.
    pub(in super::super) fn section_order(&self) -> Vec<S> {
        let mut order = Vec::new();
        for dock in [&self.dock, &self.left_dock].into_iter().flatten() {
            dock.sections(&mut order);
        }
        order
    }

    /// The sections of each area of a sidebar, in reading order.
    #[cfg(test)]
    pub(in super::super) fn areas(&self, side: InspectorSide) -> Vec<Vec<S>> {
        fn visit<S: Copy>(dock: &DockLayout<S>, areas: &mut Vec<Vec<S>>) {
            match dock {
                DockLayout::Stack { sections, .. } => areas.push(sections.clone()),
                DockLayout::Split { first, second, .. } => {
                    visit(first, areas);
                    visit(second, areas);
                }
            }
        }
        let mut areas = Vec::new();
        let dock = match side {
            InspectorSide::Left => &self.left_dock,
            InspectorSide::Right => &self.dock,
        };
        if let Some(dock) = dock {
            visit(dock, &mut areas);
        }
        areas
    }

    fn height(&self, section: S) -> f32 {
        self.heights.get(section.index()).copied().unwrap_or(0.)
    }

    fn set_height(&mut self, section: S, height: f32) {
        let index = section.index();
        if self.heights.len() <= index {
            self.heights.resize(index + 1, 0.);
        }
        self.heights[index] = height;
    }

    fn dock_section(&mut self, section: S, side: InspectorSide, target: DropTarget) {
        let visibility = self.visibility;
        let dock = self.dock_mut(side);
        let mut index = target.index;
        if target.side == Side::Center
            && let Some(DockLayout::Stack { sections, .. }) = dock.stack_mut(target.pane)
        {
            // Translate the visible insertion slot into the stored section order.
            index = sections
                .iter()
                .copied()
                .filter(|s| *s != section)
                .enumerate()
                .filter(|(_, neighbor)| neighbor.visible(visibility))
                .nth(target.index)
                .map_or(sections.len(), |(index, _)| index);
        }
        if dock.dock(section, target.pane, target.side, index) {
            self.dock_mut(side.other()).remove(section);
        }
    }

    fn insertion_index(&self, sections: &[S], section: S, pointer_y: f32, spacing: f32) -> usize {
        let mut top = 0.;
        let mut index = 0;
        for &neighbor in sections {
            let height = self.height(neighbor);
            if neighbor != section {
                if pointer_y < top + (height - spacing).max(0.) * 0.5 {
                    break;
                }
                index += 1;
            }
            // Keep the dragged section's slot in the coordinate system, so a
            // neighbor must be crossed halfway before it moves into that slot.
            top += height;
        }
        index
    }

    /// Starts a frame of both sidebars. Call it before [`Self::show_side`].
    pub(in super::super) fn begin(&mut self, ui: &egui::Ui) {
        self.drop_target = None;
        if !ui.is_enabled()
            || !egui::DragAndDrop::has_payload_of_type::<S>(ui.ctx())
            || self
                .drag
                .is_some_and(|drag| !drag.section.visible(self.visibility))
        {
            self.cancel_drag(ui.ctx());
        }
    }

    pub(in super::super) fn cancel_drag(&mut self, ctx: &egui::Context) {
        if self.drag.take().is_some() {
            egui::DragAndDrop::clear_payload(ctx);
        }
    }

    /// Draws one sidebar's areas and sections, filling `ui`. Returns whether the
    /// section order changed.
    pub(in super::super) fn show_side<H: SectionContents<S> + ?Sized>(
        &mut self,
        ui: &mut egui::Ui,
        side: InspectorSide,
        host: &mut H,
    ) -> bool {
        let ctx = ui.ctx().clone();
        let rect = ui.available_rect_before_wrap();
        let mut panes = Vec::new();
        let dragging = self.drag;
        let visibility = self.visibility;
        let merge = self
            .dock_mut(side)
            .panes(ui, side, rect, &mut panes, dragging.is_some(), visibility);
        let pointer = ctx.pointer_interact_pos();
        let mut target = dragging
            .filter(|_| ui.is_enabled())
            .and_then(|_| pointer)
            .filter(|p| ui.clip_rect().contains(*p))
            .and_then(|p| find_drop_target(&panes, p));
        for pane in panes {
            if pane.rect.width() <= 1. || pane.rect.height() <= 1. || pane.sections.is_empty() {
                continue;
            }
            let mut pane_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("inspector_stack", S::ID_SALT, side, pane.id))
                    .max_rect(pane.rect),
            );
            pane_ui.set_clip_rect(pane.rect.intersect(ui.clip_rect()));
            if let [section] = pane.sections.as_slice()
                && dragging.is_none()
                && let Some(placeholder) = host.pane_placeholder(*section)
            {
                placeholder.show(&mut pane_ui);
                continue;
            }
            if let [section] = pane.sections.as_slice()
                && dragging.is_none()
                && section.fills_pane()
                && host.scrolls_own_body(*section, pane.rect.size())
            {
                // No outer ScrollArea: even a few points of excess content or
                // a restored stack offset would move the fixed header/footer.
                egui::Frame::NONE.inner_margin(INSPECTOR_MARGIN).show(&mut pane_ui, |ui| {
                    let height = ui.available_height();
                    self.stack(ui, &pane.sections, host, None, Some(height), false);
                });
                continue;
            }
            let key = if pane.id == 0 {
                S::scroll_key(side).to_owned()
            } else {
                format!("{}/{}", S::scroll_key(side), pane.id)
            };
            let scroll = restored_scroll_area(
                &pane_ui,
                &key,
                egui::ScrollArea::vertical()
                    .id_salt(("inspector_stack_scroll", pane.id))
                    .content_margin(INSPECTOR_MARGIN)
                    .auto_shrink([false, false]),
            )
            .show_viewport(&mut pane_ui, |ui, viewport| {
                let mut sections = pane.sections.clone();
                let mut show_insertion_slot = false;
                if let Some(drag) = dragging {
                    if let (Some(target), Some(pointer)) = (&mut target, pointer)
                        && target.pane == pane.id
                        && target.side == Side::Center
                    {
                        // Start from the last preview so a stationary pointer
                        // cannot keep moving sections underneath itself.
                        if let Some((previous_side, pane_id, index)) = drag.insertion
                            && previous_side == side
                            && pane_id == pane.id
                        {
                            sections.retain(|s| *s != drag.section);
                            sections.insert(index.min(sections.len()), drag.section);
                        }
                        target.index = self.insertion_index(
                            &sections,
                            drag.section,
                            pointer.y - ui.cursor().min.y,
                            ui.spacing().item_spacing.y,
                        );
                        sections.retain(|s| *s != drag.section);
                        sections.insert(target.index, drag.section);
                        show_insertion_slot = true;
                    } else if !target.is_some_and(|target| target.pane == pane.id) {
                        sections.retain(|s| *s != drag.section);
                    }
                }
                let fill_height = (pane.sections.len() == 1
                    && sections.len() == 1
                    && pane.sections[0].fills_pane())
                    .then_some((viewport.height() - 2. * f32::from(INSPECTOR_MARGIN)).max(0.));
                self.stack(
                    ui,
                    &sections,
                    host,
                    dragging,
                    fill_height,
                    show_insertion_slot,
                );
                if target.is_some_and(|t| t.pane == pane.id)
                    && let Some(pointer) = pointer
                    && ui.input(|i| i.pointer.primary_down())
                {
                    let clip = pane.rect;
                    let speed = ((clip.top() + 32. - pointer.y).max(0.)
                        - (pointer.y - (clip.bottom() - 32.)).max(0.))
                        * 24.;
                    if speed != 0. {
                        let dt = ui.input(|i| i.stable_dt.min(0.05));
                        ui.scroll_with_delta_animation(
                            egui::vec2(0., speed * dt),
                            egui::style::ScrollAnimation::none(),
                        );
                        ctx.request_repaint();
                    }
                }
            });
            remember_scroll(&ctx, &key, scroll.state.clamped_offset());
        }
        ui.allocate_rect(rect, Sense::hover());
        let mut changed = false;
        if let Some(split) = merge {
            self.dock_mut(side).merge_split(split);
            changed = true;
            ctx.request_repaint();
        }
        if let Some(target) = target {
            if target.side != Side::Center || self.is_empty(side) {
                let colors = Palette::for_ui(ui);
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("inspector_drop_preview"),
                ));
                painter.rect(
                    target.preview.shrink(2.),
                    6,
                    colors.green.linear_multiply(0.15),
                    Stroke::new(2., colors.green),
                    egui::StrokeKind::Inside,
                );
            }
            self.drop_target = Some((side, target));
        }
        changed
    }

    /// Ends a frame of both sidebars: draws the dragged section under the pointer
    /// and docks it on release. Returns whether the section order changed.
    pub(in super::super) fn finish<H: SectionContents<S> + ?Sized>(
        &mut self,
        ui: &mut egui::Ui,
        host: &mut H,
    ) -> bool {
        let Some(mut drag) = self.drag else {
            return false;
        };
        let ctx = ui.ctx().clone();
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        if drag.started_pass != ctx.cumulative_pass_nr()
            && let Some(pointer) = ctx.pointer_interact_pos()
        {
            section_panel(
                ui,
                host,
                drag.section,
                pointer - drag.grab_offset,
                drag.width,
                drag.fill_height,
                true,
            );
        }
        let mut changed = false;
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
            if let Some((side, target)) = self.drop_target {
                self.dock_section(drag.section, side, target);
                changed = true;
            }
            self.drag = None;
            egui::DragAndDrop::clear_payload(&ctx);
            ctx.request_repaint();
        } else {
            drag.insertion = self
                .drop_target
                .filter(|(_, target)| target.side == Side::Center)
                .map(|(side, target)| (side, target.pane, target.index));
            self.drag = Some(drag);
        }
        changed
    }

    fn stack<H: SectionContents<S> + ?Sized>(
        &mut self,
        ui: &mut egui::Ui,
        sections: &[S],
        host: &mut H,
        dragging: Option<InspectorDrag<S>>,
        fill_height: Option<f32>,
        show_insertion_slot: bool,
    ) {
        let origin = ui.cursor().min;
        let width = ui.available_width();
        let spacing = ui.spacing().item_spacing.y;
        let colors = Palette::for_ui(ui);
        let mut top = 0.;
        for &section in sections {
            let pos = origin + egui::vec2(0., top);
            if dragging.is_some_and(|drag| drag.section == section) {
                if show_insertion_slot {
                    let slot = Rect::from_min_size(
                        pos,
                        egui::vec2(width, (self.height(section) - spacing - 4.).max(0.)),
                    );
                    ui.painter().rect(
                        slot,
                        8,
                        colors.canvas,
                        Stroke::new(1., colors.green),
                        egui::StrokeKind::Inside,
                    );
                }
            } else {
                let (header, height) =
                    section_panel(ui, host, section, pos, width, fill_height, false);
                self.set_height(section, height + spacing);
                if self.drag.is_none() && header.drag_started_by(egui::PointerButton::Primary) {
                    let press = ui
                        .input(|i| i.pointer.press_origin())
                        .unwrap_or(header.rect.center());
                    if fill_height.is_some() {
                        // A full-height section only needs a header-sized insertion slot.
                        self.set_height(section, header.rect.height() + spacing);
                    }
                    self.drag = Some(InspectorDrag {
                        section,
                        // Anchor to the visible header even when its section has scrolled.
                        grab_offset: press - header.rect.min,
                        width,
                        fill_height,
                        insertion: None,
                        started_pass: ui.ctx().cumulative_pass_nr(),
                    });
                    egui::DragAndDrop::set_payload(ui.ctx(), section);
                    ui.ctx().request_repaint();
                }
            }
            top += self.height(section);
        }
        ui.allocate_space(egui::vec2(width, (top - spacing).max(0.)));
    }
}

pub(in super::super) fn show_docked_sidebar(
    ui: &mut egui::Ui,
    panel: egui::Panel,
    width: f32,
    open: bool,
    contents: impl FnOnce(&mut egui::Ui),
) -> Option<Rect> {
    let mut expanded = open;
    panel
        .exact_size(width)
        .resizable(false)
        .show_separator_line(true)
        .frame(egui::Frame::new().fill(Palette::sidebar_fill(ui)))
        .show_collapsible(ui, &mut expanded, |ui| {
            if !open {
                let opacity = ui.opacity();
                ui.disable();
                ui.set_opacity(opacity);
            }
            ui.spacing_mut().scroll.bar_outer_margin = 0.;
            contents(ui);
        })
        .map(|panel| panel.response.rect)
}

impl<S: DockSection> SidebarLayout<S> {
    /// Shows a stage's docked left and right sidebars. Call it before the stage's
    /// central panel. `widths` holds the left and right sidebar widths shared with
    /// Design; dragging a sidebar's inner edge updates them.
    pub(in super::super) fn show_stage_sidebars<H: SectionContents<S> + ?Sized>(
        &mut self,
        ui: &mut egui::Ui,
        widths: &mut [f32; 2],
        centre_min_width: f32,
        host: &mut H,
    ) {
        const SIDES: [InspectorSide; 2] = [InspectorSide::Left, InspectorSide::Right];
        self.ensure_restored();
        self.visibility = host.stage_visibility();
        self.begin(ui);
        let open = host.stage_sidebars_open();
        if !open {
            self.cancel_drag(ui.ctx());
        }
        let footer_lists = SIDES.map(|side| {
            let section = host.footer_list(side)?;
            Some((section, host.sidebar_list(section)?))
        });
        let shown = [0, 1].map(|i| {
            !self.is_empty(SIDES[i]) || host.has_footer(SIDES[i]) || footer_lists[i].is_some()
        });
        let empty_width = if self.is_dragging() || S::reserve_empty_side(self.visibility) {
            EMPTY_INSPECTOR_WIDTH
        } else {
            0.
        };
        let available = ui.available_width();
        let sizes = stage_side_widths(
            available,
            centre_min_width,
            shown[0].then_some(widths[0]),
            shown[1].then_some(widths[1]),
            empty_width,
        );
        let fill = Palette::sidebar_fill(ui);
        let mut rects = [None; 2];
        for (index, side) in SIDES.into_iter().enumerate() {
            if !shown[index] && empty_width == 0. {
                continue;
            }
            let panel = match side {
                InspectorSide::Left => egui::Panel::left((S::ID_SALT, "left_sidebar")),
                InspectorSide::Right => egui::Panel::right((S::ID_SALT, "right_sidebar")),
            };
            rects[index] = show_docked_sidebar(ui, panel, sizes[index], open, |ui| {
                let list = footer_lists[index].as_ref();
                if host.has_footer(side) || list.is_some() {
                    let mut footer = egui::Panel::bottom((S::ID_SALT, side, "footer"))
                        .resizable(false)
                        .default_size(57.)
                        .min_size(0.)
                        .show_separator_line(true);
                    let margin = if let Some((section, list)) = list {
                        let margin = list.footer_margin(ui, *section);
                        footer = footer.exact_size(list.footer_height(ui, *section, margin));
                        margin
                    } else {
                        egui::Margin::symmetric(INSPECTOR_MARGIN + 6, 12)
                    };
                    footer.frame(egui::Frame::NONE.fill(fill).inner_margin(margin))
                        .show(ui, |ui| {
                            if let Some((section, list)) = list {
                                list.show_footer(ui, host, *section);
                            } else {
                                workshop_controls::controls(ui);
                                ui.visuals_mut().disabled_alpha = 0.4;
                                ui.spacing_mut().interact_size.y = 32.;
                                host.section_footer(ui, side);
                            }
                        });
                }
                self.show_side(ui, side, host);
            });
        }
        self.finish(ui, host);
        if !open {
            return;
        }
        let maximum = (available - centre_min_width).clamp(MIN_INSPECTOR_WIDTH, MAX_INSPECTOR_WIDTH);
        for (index, side) in SIDES.into_iter().enumerate() {
            if !shown[index] {
                continue;
            }
            let Some(rect) = rects[index] else {
                continue;
            };
            let (edge, direction) = match side {
                InspectorSide::Left => (rect.right(), 1.),
                InspectorSide::Right => (rect.left(), -1.),
            };
            let grab = ui.style().interaction.resize_grab_radius_side;
            let handle = Rect::from_min_max(
                egui::pos2(edge - grab, rect.top()),
                egui::pos2(edge + grab, rect.bottom()),
            );
            let resize = ui.interact(
                handle,
                ui.scope_id().with(("stage_sidebar_resize", S::ID_SALT, side)),
                Sense::click_and_drag(),
            );
            if resize.hovered() || resize.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if resize.dragged() {
                widths[index] = (rect.width() + direction * ui.input(|i| i.pointer.delta().x))
                    .clamp(MIN_INSPECTOR_WIDTH, maximum);
                ui.ctx().request_repaint();
            }
        }
    }
}

/// The widths of a stage's sidebars around a centre of at least `centre_min_width`.
/// An empty side reserves only the requested drag-and-drop strip.
pub(in super::super) fn stage_side_widths(
    available: f32,
    centre_min_width: f32,
    left: Option<f32>,
    right: Option<f32>,
    empty_width: f32,
) -> [f32; 2] {
    let budget = (available - centre_min_width).max(0.);
    match (left, right) {
        (Some(left), Some(right)) => {
            let minimum = MIN_INSPECTOR_WIDTH.min(budget / 2.);
            let left = left.clamp(minimum, (budget - minimum).max(minimum));
            let right = right.clamp(minimum, (budget - left).max(minimum));
            [left, right]
        }
        (Some(width), None) | (None, Some(width)) => {
            let budget = (budget - empty_width).max(0.);
            let width = width.clamp(MIN_INSPECTOR_WIDTH.min(budget), budget);
            if left.is_some() {
                [width, empty_width]
            } else {
                [empty_width, width]
            }
        }
        (None, None) => [empty_width; 2],
    }
}

fn section_panel<S: DockSection, H: SectionContents<S> + ?Sized>(
    ui: &mut egui::Ui,
    host: &mut H,
    section: S,
    pos: Pos2,
    width: f32,
    fill_height: Option<f32>,
    floating: bool,
) -> (egui::Response, f32) {
    let id = egui::Id::unique(("inspector_section", section.key()));
    let mut builder = egui::UiBuilder::new()
        .scope_id(id)
        .max_rect(Rect::from_min_max(
            pos,
            egui::pos2(
                pos.x + width,
                fill_height.map_or(f32::INFINITY, |height| pos.y + height),
            ),
        ))
        .layout(egui::Layout::top_down(egui::Align::Min));
    if floating {
        builder = builder.layer_id(egui::LayerId::new(egui::Order::Tooltip, id));
    }
    let mut panel_ui = ui.new_child(builder);
    if floating {
        panel_ui.set_clip_rect(ui.ctx().viewport_rect());
        let opacity = panel_ui.opacity();
        panel_ui.disable();
        panel_ui.set_opacity(opacity);
    }
    let background = floating.then(|| panel_ui.painter().add(egui::Shape::Noop));
    let list = host.sidebar_list(section);
    let note = host.section_header_note(ui.ctx(), section);
    let count = list.as_ref().map_or_else(|| host.section_count(section), |list| list.total);
    let style = SectionStyle {
        default_open: section.default_open(),
        action: list.as_ref().map_or_else(|| section.header_action(), |list| list.controls),
        count,
        note: note.as_deref(),
        compact: section.compact(),
        heading_size: section.heading_size(),
        divider: section.header_divider(count),
        flush: list.is_some() || section.flush_body(),
    };
    let context_title = host.context_title(section);
    let panel = inspector_section_styled(
        &mut panel_ui,
        context_title.as_deref().unwrap_or_else(|| list.as_ref().map_or_else(|| section.title(), |list| list.title)),
        section.key(),
        style,
        fill_height,
        (!floating).then_some(ui.clip_rect()),
        |ui| {
            let rows = |host: &mut H, ui: &mut egui::Ui| host.section_contents(ui, section, fill_height.is_some());
            if let Some(list) = &list {
                list.show(ui, host, rows);
            } else {
                rows(host, ui);
            }
        },
    );
    if !floating && host.take_scroll_request(section) {
        // Reveal the header and as many controls as fit in the current pane.
        let height = panel.response.rect.height().min(ui.clip_rect().height());
        let target = Rect::from_min_size(pos, egui::vec2(width, height));
        ui.scroll_to_rect_animation(target, None, egui::style::ScrollAnimation::none());
    }
    if let Some(background) = background {
        panel_ui.painter().set(
            background,
            egui::Shape::rect_filled(panel.response.rect, 6, Palette::sidebar_fill(ui)),
        );
    }
    let header = panel
        .inner
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text(tr!(
            "inspector_docking.drop_within_15px_inside_an_area_s_edge"
        ));
    let action_rect = match style.action {
        InspectorHeaderAction::None => None,
        InspectorHeaderAction::BeforeChevron => {
            Some(inspector_header_action_rect(header.rect, HEADER_ACTION_SIZE))
        }
        InspectorHeaderAction::AddBeforeChevron => {
            Some(inspector_header_action_rect(header.rect, MATERIAL_ADD_WIDTH))
        }
        InspectorHeaderAction::AtRight | InspectorHeaderAction::AddAtRight => {
            let action_width = style.action.trailing_width(ui);
            Some(Rect::from_center_size(
                egui::pos2(pos.x + width - action_width / 2., header.rect.center().y),
                egui::vec2(action_width, HEADER_ACTION_SIZE),
            ))
        }
    };
    if let Some(rect) = action_rect {
        // Use the header's layer so the button follows sticky and floating headers.
        let mut action_ui = panel_ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("inspector_header_action", section.key()))
                .layer_id(header.layer_id)
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        action_ui.set_clip_rect(panel_ui.clip_rect().intersect(
            Rect::from_x_y_ranges(panel.response.rect.x_range(), header.rect.y_range()),
        ));
        host.section_header_action(&mut action_ui, section, rect);
    }
    (header, panel_ui.min_rect().height())
}

impl BenchUpApp {
    pub(in super::super) fn begin_inspector_layout(&mut self, ui: &egui::Ui) {
        let layout = &mut self.inspector_layout;
        if layout.left_dock.is_none() {
            *layout = InspectorLayout::restore(layout.dock.as_ref(), None, &self.inspector_order);
            self.inspector_order = layout.order();
        }
        layout.visibility = SectionVisibility {

            show_router: self.tool == Tool::Router || self.router_editor.active,
        };
        layout.begin(ui);
    }

    pub(in super::super) fn cancel_inspector_drag(&mut self, ctx: &egui::Context) {
        self.inspector_layout.cancel_drag(ctx);
    }

    pub(in super::super) fn inspector_contents(&mut self, ui: &mut egui::Ui, side: InspectorSide) {
        let mut layout = std::mem::take(&mut self.inspector_layout);
        if layout.show_side(ui, side, self) {
            self.inspector_order = layout.order();
        }
        self.inspector_layout = layout;
    }

    pub(in super::super) fn finish_inspector_layout(&mut self, ui: &mut egui::Ui) {
        let mut layout = std::mem::take(&mut self.inspector_layout);
        if layout.finish(ui, self) {
            self.inspector_order = layout.order();
        }
        self.inspector_layout = layout;
    }
}

impl DockSection for InspectorSection {
    type Visibility = SectionVisibility;
    const SECTIONS: &'static [Self] = &InspectorSection::ALL;
    const ID_SALT: &'static str = "design";

    fn index(self) -> usize {
        InspectorSection::index(self)
    }

    fn key(self) -> &'static str {
        self.id()
    }

    fn title(self) -> &'static str {
        InspectorSection::title(self)
    }

    fn default_open(self) -> bool {
        InspectorSection::default_open(self)
    }

    fn default_side(self) -> InspectorSide {
        if self == Self::Outliner {
            InspectorSide::Left
        } else {
            InspectorSide::Right
        }
    }

    fn scroll_key(side: InspectorSide) -> &'static str {
        match side {
            InspectorSide::Left => "inspector_left",
            InspectorSide::Right => "sidebar_right",
        }
    }

    fn visible(self, visibility: Self::Visibility) -> bool {
        InspectorSection::visible(self, visibility)
    }

    fn fills_pane(self) -> bool {
        self != Self::Router
    }

    fn header_action(self) -> InspectorHeaderAction {
        match self {
            Self::Materials => InspectorHeaderAction::AddBeforeChevron,
            Self::TimeCostEstimates => InspectorHeaderAction::BeforeChevron,
            Self::Outliner => InspectorHeaderAction::AtRight,
            _ => InspectorHeaderAction::None,
        }
    }

    fn compact(self) -> bool {
        matches!(self, Self::EntityInfo | Self::Joints | Self::Materials | Self::MaterialEstimate)
    }

    fn header_divider(self, count: Option<usize>) -> bool {
        self != Self::Joints && self.compact() && count.is_some()
    }

    fn flush_body(self) -> bool {
        self == Self::Outliner
    }
}

impl SectionContents<InspectorSection> for BenchUpApp {
    fn sidebar_list(&self, section: InspectorSection) -> Option<SidebarList<Self>> {
        if section == InspectorSection::Joints {
            return Some(SidebarList::new(section, self.selected_joint_ids().len(), |app: &mut Self| {
                ListSearch::new("design/joints/search", tr!("joinery.find_joint"), &mut app.joinery.selected_joints_search)
            }));
        }
        (section == InspectorSection::Outliner).then(|| SidebarList::new(
            section, self.doc.model.objects.len(), BenchUpApp::parts_search_input,
        ))
    }

    fn section_contents(&mut self, ui: &mut egui::Ui, section: InspectorSection, fill_pane: bool) {
        match section {
            InspectorSection::Outliner => self.outliner_rows(ui, fill_pane, None),
            InspectorSection::EntityInfo => self.entity_info_contents(ui),
            InspectorSection::TimeCostEstimates => self.time_estimates_contents(ui),
            InspectorSection::Materials => self.materials_contents(ui),
            InspectorSection::MaterialEstimate => self.material_estimate_contents(ui),
            InspectorSection::ParametricEdges => self.parametric_rows(ui),
            InspectorSection::History => self.history_contents(ui),
            InspectorSection::Router => self.router_contents(ui),
            InspectorSection::Joints => {
                let joints = self.selected_joint_ids();
                self.selected_joint_contents(ui, &joints);
            }
            InspectorSection::Components
            | InspectorSection::Units
            | InspectorSection::Tags
            | InspectorSection::Display
            | InspectorSection::View
            | InspectorSection::Fasteners
            | InspectorSection::Appearance => {}
        }
    }

    fn section_header_action(&mut self, ui: &mut egui::Ui, section: InspectorSection, rect: Rect) {
        let colors = Palette::for_ui(ui);
        match section {
            InspectorSection::Outliner => self.parts_header_controls(ui, rect),
            InspectorSection::Materials => {
                ui.visuals_mut().hyperlink_color = colors.accent;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                if ui
                    .put(
                        rect,
                        egui::Link::new(
                            RichText::new(tr!("design.add"))
                                .size(text_size::SECONDARY)
                                .color(colors.accent),
                        ),
                    )
                    .on_hover_text(tr!("design.add_material"))
                    .clicked()
                {
                    self.open_material_settings(ui.ctx());
                }
            }
            InspectorSection::TimeCostEstimates => {
                let label = tr!("inspector_docking.section_actions");
                let action = ui
                    .put(
                        rect,
                        egui::Button::new(icons::ellipsis_atom(colors.muted))
                            .min_size(rect.size())
                            .stroke(Stroke::NONE)
                            .sense(Sense::click_and_drag()),
                    )
                    .on_hover_text(label);
                action.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
                });
                crate::menu::popup(&action)
                    .align(egui::emath::RectAlign::BOTTOM_END)
                    .show(|ui| {
                        if ui
                            .add_enabled(
                                !self.project.blocked(),
                                Self::menu_item_button(
                                    ui,
                                    tr!("inspector_docking.generate_pdf"),
                                    Some("export_pdf"),
                                ),
                            )
                            .on_hover_text(tr!("inspector_docking.export_time_and_cost_estimates_as_pdf"))
                            .clicked()
                        {
                            self.export_time_estimates(ui.ctx());
                            ui.close();
                        }
                    });
            }
            _ => {}
        }
    }

    fn take_scroll_request(&mut self, section: InspectorSection) -> bool {
        section == InspectorSection::Router && std::mem::take(&mut self.router_editor.scroll_to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_list_search_matches_across_design_joinery_and_shaping() {
        use crate::app::{design_checks::Section as CheckSection, joinery_stage::JoinerySection, shaping_stage::ShapingSection};
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let mut expected = None;
            for (stage, id, hint) in [
                (MainSection::Design, OUTLINER_SEARCH_ID, tr!("design.find_part")),
                (MainSection::Design, "checks/search", tr!("checks.find")),
                (MainSection::Joinery, "joinery_stage/search", tr!("joinery.find_joint")),
                (MainSection::Shaping, shaping_stage::ROUTES_SEARCH_ID, tr!("shaping.search_routes")),
            ] {
                let ctx = egui::Context::default();
                crate::theme::apply(&ctx);
                ctx.set_theme(theme);
                let mut app = BenchUpApp::with_document(Document::default(), None, true);
                app.main_section = stage;
                let mut header = Rect::NOTHING;
                let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                    let pos = ui.cursor().min;
                    header = match stage {
                        MainSection::Design if id == "checks/search" => section_panel(ui, &mut app, CheckSection::Findings, pos, 360., None, false),
                        MainSection::Design => section_panel(ui, &mut app, InspectorSection::Outliner, pos, 360., None, false),
                        MainSection::Joinery => section_panel(ui, &mut app, JoinerySection::Joints, pos, 360., None, false),
                        MainSection::Shaping => section_panel(ui, &mut app, ShapingSection::Routes, pos, 360., None, false),
                        _ => unreachable!(),
                    }.0.rect;
                });
                let search = ctx.read_response(egui::Id::unique(id)).unwrap().rect;
                let text = output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == hint => Some(text),
                    _ => None,
                }).expect("translated search hint");
                let frame = output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.rect == search => Some(rect),
                    _ => None,
                }).expect("search field background");
                let format = &text.galley.job.sections[0].format;
                let appearance = (search.size(), search.min - header.left_bottom(),
                    text.pos - search.min, format.font_id.clone(), format.color,
                    frame.fill, frame.corner_radius, frame.stroke);
                if let Some(expected) = &expected {
                    assert_eq!(&appearance, expected, "{stage:?} in {theme:?}");
                } else {
                    expected = Some(appearance);
                }
            }
        }
    }

    #[test]
    fn hidden_sections_leave_no_empty_split_and_keep_their_saved_placement() {
        use InspectorSection::{EntityInfo, History, Joints, Materials, Router, TimeCostEstimates};

        let saved = DockLayout::Split {
            id: 7,
            horizontal: false,
            ratio: 0.5,
            first: Box::new(DockLayout::stack(&[EntityInfo])),
            second: Box::new(DockLayout::Stack {
                id: 8,
                sections: vec![History, TimeCostEstimates, Materials, Router, Joints],
            }),
        };
        let mut dock = saved.clone();
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 600.));
        let cases: [(FaceStyle, Tool, &[InspectorSection]); 7] = [
            (FaceStyle::Materials, Tool::Select, &[Materials, Joints]),
            (FaceStyle::Shaded, Tool::Select, &[Materials, Joints]),
            (FaceStyle::Wireframe, Tool::Select, &[Materials, Joints]),
            (FaceStyle::HiddenLine, Tool::Select, &[Materials, Joints]),
            (FaceStyle::Monochrome, Tool::Select, &[Materials, Joints]),
            (FaceStyle::Shaded, Tool::Router, &[Materials, Router, Joints]),
            (FaceStyle::Materials, Tool::Router, &[Materials, Router, Joints]),
        ];
        for (face_style, tool, expected) in cases {
            app.doc.display.face_style = face_style;
            app.set_tool(tool);
            let mut panes = Vec::new();
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                app.begin_inspector_layout(ui);
                dock.panes(
                    ui,
                    InspectorSide::Right,
                    rect,
                    &mut panes,
                    false,
                    app.inspector_layout.visibility,
                );
            });
            assert_eq!(panes[0].sections, [EntityInfo]);
            if expected.is_empty() {
                assert_eq!(panes.len(), 1);
                assert_eq!(panes[0].rect, rect);
            } else {
                assert_eq!(panes.len(), 2);
                assert_eq!(panes[1].sections.as_slice(), expected);
            }
            assert_eq!(dock, saved);
        }
    }

    #[test]
    fn retired_panes_are_removed_while_other_docking_survives() {
        let saved = DockLayout::Split {
            id: 90,
            horizontal: true,
            ratio: 0.5,
            first: Box::new(DockLayout::Stack {
                id: 91,
                sections: vec![
                    InspectorSection::Components,
                    InspectorSection::Fasteners,
                    InspectorSection::View,
                    InspectorSection::Units,
                ],
            }),
            second: Box::new(DockLayout::Stack {
                id: 92,
                sections: InspectorSection::ALL
                    .into_iter()
                    .filter(|section| *section != InspectorSection::Outliner)
                    .collect(),
            }),
        };
        let saved_left = DockLayout::stack(&[InspectorSection::Display, InspectorSection::Outliner]);
        let restored = InspectorLayout::restore(
            Some(&saved),
            Some(&saved_left),
            &InspectorSection::ALL,
        );
        assert_eq!(restored.order().last(), Some(&InspectorSection::Outliner));
        assert!(matches!(
            restored.dock,
            Some(DockLayout::Stack { id: 92, .. })
        ));
        assert_eq!(
            restored.left_dock,
            Some(DockLayout::stack(&[InspectorSection::Outliner]))
        );
    }
    #[test]
    fn reordering_waits_for_the_hovered_sections_midpoint_in_both_directions() {
        use InspectorSection::{EntityInfo, Outliner, Materials};

        let mut layout = InspectorLayout::default();
        // Full panels are 200, 100, and 200 points tall, plus a 10-point gap.
        layout.heights[Outliner.index()] = 210.;
        layout.heights[EntityInfo.index()] = 110.;
        layout.heights[Materials.index()] = 210.;
        let sections = [Outliner, EntityInfo, Materials];

        // The dragged slot stays in place while moving through Materials' top half.
        for pointer_y in [225., 320., 419.9] {
            assert_eq!(
                layout.insertion_index(&sections, EntityInfo, pointer_y, 10.),
                1
            );
        }
        assert_eq!(layout.insertion_index(&sections, EntityInfo, 420., 10.), 2);
        assert_eq!(layout.insertion_index(&sections, EntityInfo, 100., 10.), 1);
        assert_eq!(layout.insertion_index(&sections, EntityInfo, 99.9, 10.), 0);

        // After swapping down, hold the new position until the pointer crosses
        // the now-hovered section's midpoint in the opposite direction.
        let preview = [Outliner, Materials, EntityInfo];
        for pointer_y in [420., 400., 310.] {
            assert_eq!(
                layout.insertion_index(&preview, EntityInfo, pointer_y, 10.),
                2
            );
        }
        assert_eq!(layout.insertion_index(&preview, EntityInfo, 309.9, 10.), 1);
        let preview = [EntityInfo, Outliner, Materials];
        assert_eq!(layout.insertion_index(&preview, EntityInfo, 99.9, 10.), 0);
        assert_eq!(layout.insertion_index(&preview, EntityInfo, 209.9, 10.), 0);
        assert_eq!(layout.insertion_index(&preview, EntityInfo, 210., 10.), 1);
    }

    #[test]
    fn joining_another_stack_uses_each_full_sections_midpoint() {
        use InspectorSection::{EntityInfo, Outliner, Materials};

        let mut layout = InspectorLayout::default();
        layout.heights[Outliner.index()] = 210.;
        layout.heights[Materials.index()] = 110.;
        let sections = [Outliner, Materials];
        for (pointer_y, index) in [(99.9, 0), (100., 1), (259.9, 1), (260., 2)] {
            assert_eq!(
                layout.insertion_index(&sections, EntityInfo, pointer_y, 10.),
                index
            );
        }
    }

    #[test]
    fn edge_zones_extend_fifteen_points_inward_and_never_outward() {
        let rect = Rect::from_min_size(egui::pos2(100., 200.), egui::vec2(300., 400.));
        for (side, border, direction) in [
            (Side::Top, egui::pos2(250., 200.), egui::vec2(0., -1.)),
            (Side::Right, egui::pos2(400., 400.), egui::vec2(1., 0.)),
            (Side::Bottom, egui::pos2(250., 600.), egui::vec2(0., 1.)),
            (Side::Left, egui::pos2(100., 400.), egui::vec2(-1., 0.)),
        ] {
            for distance in [0., 0.1, 5., 10., 15.] {
                let (actual, preview) = drop_target(rect, border - direction * distance).unwrap();
                assert_eq!(actual, side);
                assert!(rect.contains_rect(preview));
                match side {
                    Side::Left | Side::Right => assert_eq!(preview.width(), 147.),
                    Side::Top | Side::Bottom => assert_eq!(preview.height(), 197.),
                    Side::Center => unreachable!(),
                }
            }
            assert_eq!(
                drop_target(rect, border - direction * 15.1),
                Some((Side::Center, rect))
            );
            for distance in [0.1, 5., 10., 30.] {
                assert!(drop_target(rect, border + direction * distance).is_none());
            }
        }
        assert_eq!(drop_target(rect, rect.center()), Some((Side::Center, rect)));
        assert_eq!(
            drop_target(rect, rect.min + egui::vec2(4., 8.)).unwrap().0,
            Side::Left
        );
        assert_eq!(
            drop_target(rect, rect.min + egui::vec2(8., 4.)).unwrap().0,
            Side::Top
        );
        assert!(drop_target(rect, rect.min - egui::vec2(1., 4.)).is_none());
        let small = Rect::from_min_size(Pos2::ZERO, egui::vec2(40., 40.));
        assert_eq!(
            drop_target(small, small.center()),
            Some((Side::Center, small))
        );
    }

    #[test]
    fn inward_bands_target_the_containing_pane_and_exclude_dividers() {
        let panes = [
            Pane {
                id: 0,
                rect: Rect::from_min_max(egui::pos2(100., 100.), egui::pos2(300., 400.)),
                sections: vec![InspectorSection::Outliner],
            },
            Pane {
                id: 1,
                rect: Rect::from_min_max(egui::pos2(306., 100.), egui::pos2(506., 400.)),
                sections: vec![InspectorSection::EntityInfo],
            },
        ];
        let target = find_drop_target(&panes, egui::pos2(105., 250.)).unwrap();
        assert_eq!((target.pane, target.side), (0, Side::Left));
        assert!(find_drop_target(&panes, egui::pos2(99., 250.)).is_none());
        assert!(find_drop_target(&panes, egui::pos2(303., 250.)).is_none());
        let target = find_drop_target(&panes, egui::pos2(295., 250.)).unwrap();
        assert_eq!((target.pane, target.side), (0, Side::Right));
        let target = find_drop_target(&panes, egui::pos2(311., 250.)).unwrap();
        assert_eq!((target.pane, target.side), (1, Side::Left));
        let target = find_drop_target(&panes, egui::pos2(330., 250.)).unwrap();
        assert_eq!((target.pane, target.side), (1, Side::Center));
        let target = find_drop_target(&panes, egui::pos2(406., 250.)).unwrap();
        assert_eq!((target.pane, target.side), (1, Side::Center));
    }

    fn assert_complete(layout: &DockLayout<InspectorSection>) {
        let mut order = Vec::new();
        layout.sections(&mut order);
        assert_eq!(order.len(), InspectorSection::COUNT);
        for section in InspectorSection::ALL {
            assert!(order.contains(&section));
        }
        assert!(layout.valid(0, &mut BTreeSet::new(), &mut Vec::new()));
    }

    #[test]
    fn all_four_edges_split_and_center_rejoins_collapsing_the_empty_source() {
        for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
            let mut layout = DockLayout::stack(&InspectorSection::ALL);
            layout.dock(InspectorSection::EntityInfo, 0, side, 0);
            assert_complete(&layout);
            let DockLayout::Split {
                horizontal,
                ratio,
                first,
                second,
                ..
            } = &layout
            else {
                panic!("expected split")
            };
            assert_eq!(*horizontal, matches!(side, Side::Left | Side::Right));
            assert_eq!(*ratio, 0.5);
            let fresh = if matches!(side, Side::Left | Side::Top) {
                first
            } else {
                second
            };
            assert!(
                matches!(fresh.as_ref(), DockLayout::Stack { sections, .. } if sections.as_slice() == [InspectorSection::EntityInfo])
            );
            layout.dock(InspectorSection::EntityInfo, 0, Side::Center, 2);
            assert_complete(&layout);
            let DockLayout::Stack { id, sections } = layout else {
                panic!("empty source should collapse")
            };
            assert_eq!(id, 0);
            assert_eq!(sections[2], InspectorSection::EntityInfo);
        }
    }

    #[test]
    fn nested_splits_accept_moves_from_other_areas_and_preserve_the_rest() {
        let mut layout = DockLayout::stack(&InspectorSection::ALL);
        layout.dock(InspectorSection::EntityInfo, 0, Side::Right, 0);
        layout.dock(InspectorSection::Materials, 0, Side::Bottom, 0);
        assert_complete(&layout);
        let mut right = layout.stack_mut(1).unwrap().clone();
        layout.dock(InspectorSection::EntityInfo, 3, Side::Left, 0);
        assert_complete(&layout);
        assert!(layout.stack_mut(1).is_none());
        layout.dock(InspectorSection::Materials, 5, Side::Center, 0);
        assert_complete(&layout);
        assert!(
            matches!(layout.stack_mut(5), Some(DockLayout::Stack { sections, .. }) if sections.as_slice() == [InspectorSection::Materials, InspectorSection::EntityInfo])
        );
        // Splitting the only section out of its own area, or missing a target,
        // must leave the layout untouched.
        let before = right.clone();
        right.dock(InspectorSection::EntityInfo, 1, Side::Bottom, 0);
        right.dock(InspectorSection::EntityInfo, 999, Side::Center, 0);
        assert_eq!(right, before);
    }

    #[test]
    fn legacy_orders_and_new_sections_restore_without_reordering_existing_areas() {
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.docking.is_none());
        let mut order = InspectorSection::ALL;
        order.rotate_right(2);
        let restored = InspectorLayout::restore(None, None, &order);
        let mut right_order: Vec<_> = order
            .into_iter()
            .filter(|s| *s != InspectorSection::Outliner)
            .collect();
        assert_eq!(restored.dock, Some(DockLayout::stack(&right_order)));
        assert_eq!(
            restored.left_dock,
            Some(DockLayout::stack(&[InspectorSection::Outliner]))
        );

        let saved = DockLayout::Split {
            id: 9,
            horizontal: true,
            ratio: 0.3,
            first: Box::new(DockLayout::Stack {
                id: 4,
                sections: vec![InspectorSection::Tags],
            }),
            second: Box::new(DockLayout::Stack {
                id: 7,
                sections: vec![
                    InspectorSection::Outliner,
                    InspectorSection::Appearance,
                    InspectorSection::EntityInfo,
                ],
            }),
        };
        let restored = InspectorLayout::restore(Some(&saved), None, &InspectorSection::ALL);
        right_order = vec![InspectorSection::EntityInfo];
        right_order.extend(InspectorSection::ALL.into_iter().filter(|s| {
            !matches!(s, InspectorSection::EntityInfo | InspectorSection::Outliner)
        }));
        assert_eq!(restored.dock, Some(DockLayout::Stack {
            id: 7,
            sections: right_order.clone(),
        }));
        right_order.push(InspectorSection::Outliner);
        assert_eq!(restored.order().as_slice(), right_order.as_slice());
    }

    #[test]
    fn invalid_saved_layouts_fall_back_to_the_legacy_order() {
        let stack = || DockLayout::stack(&InspectorSection::ALL);
        for saved in [
            DockLayout::Stack {
                id: 0,
                sections: vec![],
            },
            DockLayout::Stack {
                id: 0,
                sections: vec![InspectorSection::Materials; 2],
            },
            DockLayout::Stack {
                id: u64::MAX,
                sections: vec![InspectorSection::Materials],
            },
            DockLayout::Split {
                id: 1,
                horizontal: true,
                ratio: f32::NAN,
                first: Box::new(stack()),
                second: Box::new(stack()),
            },
            DockLayout::Split {
                id: 1,
                horizontal: true,
                ratio: 0.,
                first: Box::new(stack()),
                second: Box::new(stack()),
            },
            DockLayout::Split {
                id: 1,
                horizontal: true,
                ratio: 0.5,
                first: Box::new(stack()),
                second: Box::new(stack()),
            },
        ] {
            let defaults = InspectorLayout::restore(None, None, &InspectorSection::ALL);
            let restored = InspectorLayout::restore(Some(&saved), None, &InspectorSection::ALL);
            assert_eq!(restored.dock, defaults.dock);
            assert_eq!(restored.left_dock, defaults.left_dock);
        }
    }

    fn ui_frame(
        ctx: &egui::Context,
        app: &mut BenchUpApp,
        events: Vec<egui::Event>,
    ) -> (egui::FullOutput, Rect) {
        let mut rect = Rect::NOTHING;
        let output = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 1000.))),
                events,
                ..Default::default()
            },
            |ui| {
                rect = ui.available_rect_before_wrap();
                if app.inspector_layout.left_dock.is_none() {
                    app.inspector_layout = InspectorLayout::right_only(&app.inspector_order);
                }
                app.begin_inspector_layout(ui);
                app.inspector_contents(ui, InspectorSide::Right);
                app.finish_inspector_layout(ui);
            },
        );
        (output, rect)
    }

    #[test]
    fn parts_pane_scrolls_only_when_the_tree_overflows() {
        for count in [1, 80] {
            let ctx = egui::Context::default();
            let mut doc = Document::default();
            for index in 0..count {
                let start = DVec3::X * f64::from(index) * 2.;
                let edge = doc.model.add_edge(start, start + DVec3::Y).unwrap();
                doc.model
                    .make_object(&BTreeSet::from([edge]), false, &format!("Part {index}"))
                    .unwrap();
            }
            let mut app = BenchUpApp::with_document(doc, None, true);
            app.inspector_layout = InspectorLayout::right_only(&app.inspector_order);
            app.inspector_layout.dock = Some(DockLayout::stack(&[InspectorSection::Outliner]));
            let pane_key = InspectorSection::scroll_key(InspectorSide::Right);
            remember_scroll(&ctx, pane_key, egui::vec2(0., 100.));
            remember_scroll(&ctx, "outliner_tree", egui::vec2(0., 100.));

            ui_frame(&ctx, &mut app, vec![]);

            let preferences = app.current_inspector_preferences(&ctx);
            assert_eq!(preferences.scroll_positions[pane_key], [0., 0.]);
            assert_eq!(preferences.scroll_positions["outliner_tree"][1] > 0., count > 1);
        }
    }

    fn header_position(output: &egui::FullOutput, label: &str) -> Pos2 {
        fn locate(shape: &egui::Shape, label: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| locate(s, label)),
                _ => None,
            }
        }
        let display_label = label.to_uppercase();
        output
            .shapes
            .iter()
            .find_map(|s| locate(&s.shape, &display_label))
            .unwrap_or_else(|| panic!("Missing {label}"))
    }

    fn drag(ctx: &egui::Context, app: &mut BenchUpApp, from: Pos2, to: Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        ui_frame(
            ctx,
            app,
            vec![egui::Event::PointerMoved(from), button(from, true)],
        );
        ui_frame(ctx, app, vec![egui::Event::PointerMoved(to)]);
        ui_frame(ctx, app, vec![]);
        ui_frame(ctx, app, vec![button(to, false)]);
    }

    #[test]
    fn mouse_drags_split_on_every_edge_then_rejoin_the_hovered_center() {
        for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
            let ctx = egui::Context::default();
            ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            // Keep all headers visible and their click targets stable.
            for section in InspectorSection::ALL {
                set_section_open(&ctx, section.id(), false);
            }
            ui_frame(&ctx, &mut app, vec![]);
            let (output, rect) = ui_frame(&ctx, &mut app, vec![]);
            let from = header_position(&output, tr!("sidebar.properties"));
            let mut to = rect.center();
            match side {
                Side::Top => to.y = rect.top() + 5.,
                Side::Right => to.x = rect.right() - 5.,
                Side::Bottom => to.y = rect.bottom() - 5.,
                Side::Left => to.x = rect.left() + 5.,
                Side::Center => unreachable!(),
            }
            drag(&ctx, &mut app, from, to);
            let dock = app.inspector_layout.dock.as_ref().unwrap();
            assert_complete(dock);
            let DockLayout::Split {
                horizontal,
                first,
                second,
                ..
            } = dock
            else {
                panic!("{side:?} did not split")
            };
            assert_eq!(*horizontal, matches!(side, Side::Left | Side::Right));
            let fresh = if matches!(side, Side::Left | Side::Top) {
                first
            } else {
                second
            };
            assert!(
                matches!(fresh.as_ref(), DockLayout::Stack { sections, .. } if sections.as_slice() == [InspectorSection::EntityInfo])
            );
            let (output, _) = ui_frame(&ctx, &mut app, vec![]);
            let from = header_position(&output, tr!("sidebar.properties"));
            // Join the center of the original area, on the opposite side.
            let offset = match side {
                Side::Top => egui::vec2(0., rect.height() * 0.25),
                Side::Right => egui::vec2(-rect.width() * 0.25, 0.),
                Side::Bottom => egui::vec2(0., -rect.height() * 0.25),
                Side::Left => egui::vec2(rect.width() * 0.25, 0.),
                Side::Center => unreachable!(),
            };
            drag(&ctx, &mut app, from, rect.center() + offset);
            assert!(matches!(
                app.inspector_layout.dock,
                Some(DockLayout::Stack { id: 0, .. })
            ));
            assert_complete(app.inspector_layout.dock.as_ref().unwrap());
            assert!(!app.project.modified);
        }
    }

    #[test]
    fn escape_and_outside_releases_cancel_without_changing_the_layout() {
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for section in InspectorSection::ALL {
            set_section_open(&ctx, section.id(), false);
        }
        ui_frame(&ctx, &mut app, vec![]);
        let (output, rect) = ui_frame(&ctx, &mut app, vec![]);
        let before = app.inspector_layout.dock.clone();
        let from = header_position(&output, tr!("sidebar.properties"));
        let to = egui::pos2(rect.right() - 5., rect.center().y);
        ui_frame(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(from),
                egui::Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        ui_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(to)]);
        ui_frame(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(app.inspector_layout.drag.is_none());
        ui_frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerButton {
                pos: to,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(app.inspector_layout.dock, before);
        let (output, _) = ui_frame(&ctx, &mut app, vec![]);
        drag(
            &ctx,
            &mut app,
            header_position(&output, tr!("sidebar.properties")),
            rect.min - egui::vec2(1., 1.),
        );
        assert_eq!(app.inspector_layout.dock, before);
        assert!(app.inspector_layout.drag.is_none());
    }

    #[test]
    fn mouse_dragging_a_divider_resizes_the_areas_without_changing_their_sections() {
        for side in [Side::Right, Side::Bottom] {
            let ctx = egui::Context::default();
            ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            for section in InspectorSection::ALL {
                set_section_open(&ctx, section.id(), false);
            }
            app.inspector_layout = InspectorLayout::right_only(&app.inspector_order);
            app.inspector_layout.dock.as_mut().unwrap().dock(
                InspectorSection::EntityInfo,
                0,
                side,
                0,
            );
            let order = app.inspector_layout.order();
            ui_frame(&ctx, &mut app, vec![]);
            let (_, rect) = ui_frame(&ctx, &mut app, vec![]);
            drag(
                &ctx,
                &mut app,
                rect.center(),
                rect.center() + if side == Side::Right { egui::vec2(50., 0.) } else { egui::vec2(0., 50.) },
            );
            let Some(DockLayout::Split { ratio, .. }) = &app.inspector_layout.dock else {
                panic!()
            };
            assert!(*ratio > 0.5 && *ratio < 0.7, "{side:?}: {ratio}");
            assert_eq!(app.inspector_layout.order(), order);
            assert!(!app.project.modified);
            let mut storage = Storage::default();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.inspector_layout.dock, app.inspector_layout.dock);
        }
    }

    #[derive(Default)]
    struct Storage {
        values: std::collections::BTreeMap<String, String>,
        flushes: usize,
    }
    impl eframe::Storage for Storage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.values.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.values.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.values.remove(key);
        }
        fn flush(&mut self) {
            self.flushes += 1;
        }
    }

    #[test]
    fn sections_cross_sidebars_and_empty_docks_survive_reload() {
        use InspectorSection::{EntityInfo, Outliner};

        fn frame(
            ctx: &egui::Context,
            app: &mut BenchUpApp,
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, f32) {
            let mut left_width = 0.;
            let output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1280., 1000.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let left = ui.available_rect_before_wrap().left();
                    app.inspector_panel(ui);
                    left_width = ui.available_rect_before_wrap().left() - left;
                },
            );
            (output, left_width)
        }

        fn drag_between(ctx: &egui::Context, app: &mut BenchUpApp, from: Pos2, to: Pos2) -> f32 {
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(
                ctx,
                app,
                vec![egui::Event::PointerMoved(from), button(from, true)],
            );
            frame(ctx, app, vec![egui::Event::PointerMoved(to)]);
            let (_, left_width) = frame(ctx, app, vec![]);
            frame(ctx, app, vec![button(to, false)]);
            left_width
        }

        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |s| s.animation_time = 0.);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert_eq!(app.left_inspector_width, 300.);
        app.left_inspector_width = 365.;
        frame(&ctx, &mut app, vec![]);
        let (output, left_width) = frame(&ctx, &mut app, vec![]);
        assert!(left_width >= app.left_inspector_width);
        let outliner = header_position(&output, "Parts");
        let properties = header_position(&output, tr!("sidebar.properties"));
        assert!(outliner.x < app.left_inspector_width && properties.x > 980.);
        drag_between(&ctx, &mut app, outliner, egui::pos2(1100., 250.));
        assert!(app.inspector_layout.is_empty(InspectorSide::Left));
        assert_eq!(frame(&ctx, &mut app, vec![]).1, 0.);
        assert!(
            app.inspector_layout
                .dock
                .as_ref()
                .unwrap()
                .pane_for(Outliner)
                .is_some()
        );

        let mut storage = Storage::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushes > 0);
        assert!(!app.project.modified && app.dirty_since.is_none());
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |s| s.animation_time = 0.);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(app.inspector_layout.is_empty(InspectorSide::Left));
        assert_eq!(app.left_inspector_width, 365.);

        frame(&ctx, &mut app, vec![]);
        let (output, left_width) = frame(&ctx, &mut app, vec![]);
        assert_eq!(left_width, 0.);
        let drop_target_width = drag_between(
            &ctx,
            &mut app,
            header_position(&output, "Parts"),
            egui::pos2(12., 250.),
        );
        assert!(drop_target_width > 0. && drop_target_width < app.left_inspector_width);
        assert!(
            app.inspector_layout
                .left_dock
                .as_ref()
                .unwrap()
                .pane_for(Outliner)
                .is_some()
        );
        assert!(
            app.inspector_layout
                .dock
                .as_ref()
                .unwrap()
                .pane_for(Outliner)
                .is_none()
        );

        let (output, left_width) = frame(&ctx, &mut app, vec![]);
        assert!(left_width >= app.left_inspector_width);
        drag_between(
            &ctx,
            &mut app,
            header_position(&output, tr!("sidebar.properties")),
            egui::pos2(150., 995.),
        );
        let left = app.inspector_layout.left_dock.as_ref().unwrap();
        assert!(matches!(
            left,
            DockLayout::Split {
                horizontal: false,
                ..
            }
        ));
        assert!(left.pane_for(EntityInfo).is_some());
        assert!(
            app.inspector_layout
                .dock
                .as_ref()
                .unwrap()
                .pane_for(EntityInfo)
                .is_none()
        );
    }

    #[test]
    fn double_clicking_a_divider_merges_its_areas_and_saves_immediately() {
        for (parent_side, merge_side) in [(Side::Bottom, Side::Left), (Side::Right, Side::Top)] {
            let ctx = egui::Context::default();
            ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            for section in InspectorSection::ALL {
                set_section_open(&ctx, section.id(), section == InspectorSection::EntityInfo);
            }
            let mut dock = DockLayout::stack(&app.inspector_order);
            dock.dock(InspectorSection::Materials, 0, parent_side, 0);
            dock.dock(InspectorSection::Outliner, 0, merge_side, 0);
            app.inspector_layout = InspectorLayout::right_only(&app.inspector_order);
            app.inspector_layout.dock = Some(dock.clone());
            app.inspector_order = app.inspector_layout.order();
            let order = app.inspector_order;
            let mut storage = Storage::default();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let flushes = storage.flushes;

            ui_frame(&ctx, &mut app, vec![]);
            let (_, rect) = ui_frame(&ctx, &mut app, vec![]);
            let pos = rect.center()
                - if parent_side == Side::Bottom {
                    egui::vec2(0., rect.height() / 4.)
                } else {
                    egui::vec2(rect.width() / 4., 0.)
                };
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            ui_frame(&ctx, &mut app, vec![egui::Event::PointerMoved(pos), button(true)]);
            ui_frame(&ctx, &mut app, vec![button(false)]);
            assert_eq!(app.inspector_layout.dock.as_ref(), Some(&dock));
            ui_frame(&ctx, &mut app, vec![button(true)]);
            ui_frame(&ctx, &mut app, vec![button(false)]);

            let mut expected = dock;
            let DockLayout::Split { first, .. } = &mut expected else { panic!() };
            **first = DockLayout::Stack {
                id: 0,
                sections: order[..order.len() - 1].to_vec(),
            };
            assert_eq!(app.inspector_layout.dock.as_ref(), Some(&expected));
            assert_eq!(app.inspector_order, order);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushes > flushes);

            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.inspector_layout.dock.as_ref(), Some(&expected));
            assert_eq!(restored.inspector_order, order);
            let _ = restored_ctx.run_test_ui(Default::default(), |ui| {
                assert_eq!(restored_header_open(ui, "outliner", true), Some(false));
                assert_eq!(restored_header_open(ui, "entity_info", false), Some(true));
            });
        }
    }

    #[test]
    fn docking_ratios_and_disclosures_save_immediately_without_model_edits() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = app.doc.model.clone();
        app.inspector_layout = InspectorLayout::right_only(&app.inspector_order);
        let mut storage = Storage::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let dock = app.inspector_layout.dock.as_mut().unwrap();
        dock.dock(InspectorSection::Outliner, 0, Side::Right, 0);
        dock.dock(InspectorSection::Materials, 0, Side::Bottom, 0);
        if let DockLayout::Split { ratio, .. } = dock {
            *ratio = 0.35;
        }
        app.inspector_order = app.inspector_layout.order();
        set_section_open(&ctx, "outliner", false);
        let flushes = storage.flushes;
        // Layout changes must save even when the caller's legacy order flag is false.
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushes > flushes);
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.inspector_layout.dock, app.inspector_layout.dock);
        assert_eq!(restored.inspector_order, app.inspector_order);
        // A divider-only change saves independently of section order changes.
        if let Some(DockLayout::Split { ratio, .. }) = &mut restored.inspector_layout.dock {
            *ratio = 0.65;
        }
        let flushes = storage.flushes;
        restored.persist_inspector_changes(&restored_ctx, Some(&mut storage), false);
        assert!(storage.flushes > flushes);
        let mut refreshed = BenchUpApp::with_document(Document::default(), None, true);
        refreshed.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(
            refreshed.inspector_layout.dock,
            restored.inspector_layout.dock
        );
        let _ = restored_ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.push_id("different_docked_or_floating_scope", |ui| {
                assert_eq!(restored_header_open(ui, "outliner", true), Some(false));
            });
        });
        assert_eq!(app.doc.model, model);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
    }

    mod stage_layouts {
        use super::*;
        use crate::app::cut_list_stage::CutListSection::{self, Layout, Parts, Stock, Summary};

        type CutListLayout = SidebarLayout<CutListSection>;

        fn stack(id: u64, sections: &[CutListSection]) -> DockLayout<CutListSection> {
            DockLayout::Stack {
                id,
                sections: sections.to_vec(),
            }
        }

        fn areas(layout: &CutListLayout) -> [Vec<Vec<CutListSection>>; 2] {
            [
                layout.areas(InspectorSide::Left),
                layout.areas(InspectorSide::Right),
            ]
        }

        fn restored(storage: &Storage) -> BenchUpApp {
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&egui::Context::default(), Some(storage));
            app
        }

        #[test]
        fn cut_list_defaults_and_older_partial_or_invalid_layouts() {
            let defaults = areas(&CutListLayout::restore_stage(&SidebarDocking::default()));
            assert_eq!(defaults, [vec![vec![Parts]], vec![vec![Stock, Summary, Layout]]]);
            // Older preferences have no stage layout at all.
            let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
            assert_eq!(old.cut_list_sidebar, SidebarDocking::default());
            let app = BenchUpApp::with_document(Document::default(), None, true);
            assert_eq!(areas(&CutListLayout::restore_stage(&app.cut_list_sidebar.saved())), defaults);

            // Sections missing from a saved layout join their default side without
            // changing the saved areas.
            let saved = SidebarDocking {
                left: None,
                right: Some(DockLayout::Split {
                    id: 3,
                    horizontal: false,
                    ratio: 0.4,
                    first: Box::new(stack(0, &[Summary])),
                    second: Box::new(stack(2, &[Stock])),
                }),
            };
            let layout = CutListLayout::restore_stage(&saved);
            assert_eq!(areas(&layout), [vec![vec![Parts]], vec![vec![Summary], vec![Stock, Layout]]]);
            let Some(DockLayout::Split { ratio, .. }) = layout.dock else {
                panic!("the saved split survives");
            };
            assert_eq!(ratio, 0.4);

            for invalid in [
                SidebarDocking {
                    left: Some(stack(0, &[Parts, Summary])),
                    right: Some(stack(0, &[Stock, Summary, Layout])),
                },
                SidebarDocking {
                    left: Some(stack(0, &[Parts])),
                    right: Some(DockLayout::Split {
                        id: 3,
                        horizontal: true,
                        ratio: f32::NAN,
                        first: Box::new(stack(1, &[Stock])),
                        second: Box::new(stack(2, &[Summary, Layout])),
                    }),
                },
            ] {
                assert_eq!(areas(&CutListLayout::restore_stage(&invalid)), defaults);
            }
        }

        #[test]
        fn preferences_saved_before_stage_layouts_keep_design_and_default_the_cut_list() {
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&ctx, None);
            let dock = app.inspector_layout.dock.as_mut().unwrap();
            assert!(dock.dock(InspectorSection::Joints, 0, Side::Right, 0));
            app.inspector_order = app.inspector_layout.order();
            let mut storage = Storage::default();
            app.persist_inspector_changes(&ctx, Some(&mut storage), true);

            // Remove the Cut list layout, as versions before it saved the preferences.
            let raw = storage.values[PREFERENCE_KEY].clone();
            let start = raw.find("cut_list_sidebar:").expect("saved cut list layout");
            let open = start + raw[start..].find('(').unwrap();
            let mut depth = 0;
            let mut end = open;
            for (offset, character) in raw[open..].char_indices() {
                match character {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = open + offset + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let older = format!("{}{}", &raw[..start], raw[end..].trim_start_matches(','));
            assert!(!older.contains("cut_list_sidebar"));
            storage.values.insert(PREFERENCE_KEY.into(), older);

            let restored = restored(&storage);
            assert_eq!(restored.inspector_layout.dock, app.inspector_layout.dock);
            assert_eq!(restored.inspector_layout.left_dock, app.inspector_layout.left_dock);
            assert_eq!(restored.inspector_order, app.inspector_order);
            assert_eq!(
                areas(&restored.cut_list_sidebar),
                [vec![vec![Parts]], vec![vec![Stock, Summary, Layout]]]
            );
        }

        #[test]
        fn estimate_layout_saves_independently_without_a_model_edit() {
            use crate::app::estimate_stage::Section::{Breakdown, Materials, Parts, Pricing, Quote, Totals};
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&ctx, None);
            assert_eq!(app.estimate_sidebar.areas(InspectorSide::Left), [vec![Parts, Breakdown]]);
            assert_eq!(app.estimate_sidebar.areas(InspectorSide::Right), [vec![Materials, Pricing, Quote, Totals]]);
            let design = app.inspector_layout.saved();
            let cut_list = app.cut_list_sidebar.saved();
            let mut storage = Storage::default();
            app.estimate_sidebar.dock_section(Materials, InspectorSide::Left, DropTarget {
                pane: 0, side: Side::Center, index: 1, preview: Rect::NOTHING,
            });
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(!app.project.modified && app.dirty_since.is_none());
            let restored = restored(&storage);
            assert_eq!(restored.estimate_sidebar.areas(InspectorSide::Left), [vec![Parts, Breakdown, Materials]]);
            assert_eq!(restored.estimate_sidebar.areas(InspectorSide::Right), [vec![Pricing, Quote, Totals]]);
            assert_eq!(restored.inspector_layout.saved(), design);
            assert_eq!(restored.cut_list_sidebar.saved(), cut_list);
        }

        #[test]
        fn joinery_layout_saves_without_a_model_edit() {
            use crate::app::joinery_stage::JoinerySection::{self, Contacts, Editor, Joints, Outliner};
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&ctx, None);
            assert_eq!(app.joinery_sidebar.areas(InspectorSide::Left), [vec![Outliner, Joints, Contacts]]);
            assert_eq!(app.joinery_sidebar.areas(InspectorSide::Right), [vec![Editor]]);
            let design = app.inspector_layout.saved();
            let cut_list = app.cut_list_sidebar.saved();
            let mut storage = Storage::default();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let flushes = storage.flushes;
            app.joinery_sidebar.dock_section(Editor, InspectorSide::Left, DropTarget {
                pane: 0, side: Side::Center, index: 1, preview: Rect::NOTHING,
            });
            app.joinery_sidebar.dock_section(Contacts, InspectorSide::Right, DropTarget {
                pane: 0, side: Side::Center, index: 0, preview: Rect::NOTHING,
            });
            set_section_open(&ctx, Contacts.key(), true);
            app.joinery.contacts_search = "rail".into();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushes > flushes);
            assert!(!app.project.modified && app.dirty_since.is_none());
            let restored = restored(&storage);
            assert!(!Outliner.visible(()));
            assert!(!Contacts.visible(()));
            assert_eq!(restored.joinery_sidebar.areas(InspectorSide::Left), [vec![Outliner, Joints, Editor]]);
            assert!(restored.joinery_sidebar.is_empty(InspectorSide::Right));
            assert_eq!(restored.joinery.contacts_search, "rail");
            let footer: Option<JoinerySection> = restored.footer_list(InspectorSide::Left);
            assert_eq!(footer, Some(Contacts));
            assert_eq!(restored.inspector_layout.saved(), design);
            assert_eq!(restored.cut_list_sidebar.saved(), cut_list);
        }

        #[test]
        fn joinery_empty_project_keeps_the_stacked_editor_header_above_its_hint() {
            use crate::app::joinery_stage::JoinerySection::{Editor, Joints};
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.switch_main_section(MainSection::Joinery, &ctx);
            app.joinery_sidebar = SidebarLayout::restore_stage(&SidebarDocking {
                left: None,
                right: Some(DockLayout::stack(&[Editor, Joints])),
            });
            let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                app.joinery_stage_sidebars(ui);
            });
            let label = tr!("joinery.add_touching_parts");
            let hint = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == label => Some(text.pos),
                    _ => None,
                })
                .expect("stacked editor guidance");
            assert!(header_position(&output, Editor.title()).y < hint.y);
            assert!(hint.y < header_position(&output, Joints.title()).y);
        }

        #[test]
        fn joinery_empty_project_preserves_the_editor_split_and_its_disclosure() {
            use crate::app::joinery_stage::JoinerySection::{Contacts, Editor, Joints, Outliner};
            let saved = SidebarDocking {
                left: Some(DockLayout::Split {
                    id: 1, horizontal: false, ratio: 0.4,
                    first: Box::new(DockLayout::stack(&[Outliner, Editor])),
                    second: Box::new(DockLayout::Stack { id: 2, sections: vec![Joints, Contacts] }),
                }),
                right: Some(DockLayout::stack(&[])),
            };
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            let ctx = egui::Context::default();
            app.switch_main_section(MainSection::Joinery, &ctx);
            app.joinery_sidebar = SidebarLayout::restore_stage(&saved);
            set_section_open(&ctx, Editor.key(), false);
            for has_geometry in [false, true, false] {
                if has_geometry { crate::test_ui::add_part(&mut app.doc.model); }
                else { app.doc.model = Model::default(); }
                let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                    app.joinery_stage_sidebars(ui);
                    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 600.));
                    let mut panes = Vec::new();
                    let side = InspectorSide::Left;
                    app.joinery_sidebar.dock_mut(side).panes(ui, side, rect, &mut panes, false, ());
                    assert_eq!(panes.len(), 2);
                    assert_eq!(panes[0].sections, [Editor]);
                    assert_eq!(panes[1].sections, [Joints]);
                    assert_eq!(app.pane_placeholder(Editor).is_some(), !has_geometry);
                });
                assert_eq!(app.joinery_sidebar.saved(), saved);
                assert_eq!(remembered_section_open(&ctx, Editor.key()), Some(false));
            }
        }

        #[test]
        fn shaping_hides_legacy_sections_without_leaving_an_empty_split() {
            use crate::app::shaping_stage::ShapingSection::*;
            let saved = SidebarDocking {
                left: Some(DockLayout::stack(&[Routes])),
                right: Some(DockLayout::Split {
                    id: 1,
                    horizontal: false,
                    ratio: 0.4,
                    first: Box::new(DockLayout::stack(&[
                        Tools, History, CrossSection, Outliner, SharpEdges,
                    ])),
                    second: Box::new(DockLayout::Stack {
                        id: 2,
                        sections: vec![Editor, Estimate],
                    }),
                }),
            };
            let mut layout = SidebarLayout::restore_stage(&saved);
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 600.));
            let side = InspectorSide::Right;
            let _ = egui::Context::default().run_test_ui(egui::RawInput::default(), |ui| {
                let mut panes = Vec::new();
                layout.dock_mut(side).panes(ui, side, rect, &mut panes, false, ());
                assert_eq!(panes.len(), 1);
                assert_eq!(panes[0].rect, rect);
                assert_eq!(panes[0].sections, [Editor]);
            });
            assert_eq!(layout.saved(), saved);
        }

        #[test]
        fn shaping_layout_saves_without_a_model_edit_and_preserves_other_stages() {
            use crate::app::shaping_stage::ShapingSection::{self, *};
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&ctx, None);
            assert_eq!(app.shaping_sidebar.areas(InspectorSide::Left), [vec![Routes, Outliner, SharpEdges]]);
            assert_eq!(app.shaping_sidebar.areas(InspectorSide::Right), [vec![Tools, Editor, Estimate, History, CrossSection]]);
            let mut storage = Storage::default();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let flushes = storage.flushes;
            assert!(app.shaping_filter.is_empty());
            app.shaping_filter = "Roundover".into();
            app.shaping_sidebar.dock_section(Editor, InspectorSide::Left, DropTarget {
                pane: 0, side: Side::Center, index: 1, preview: Rect::NOTHING,
            });
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushes > flushes);
            assert!(!app.project.modified && app.dirty_since.is_none());
            let restored = restored(&storage);
            assert_eq!(restored.shaping_filter, "Roundover");
            assert!(!Outliner.visible(()));
            assert!(!SharpEdges.visible(()));
            let footer: Option<ShapingSection> = restored.footer_list(InspectorSide::Left);
            assert_eq!(footer, Some(SharpEdges));
            assert_eq!(restored.shaping_sidebar.areas(InspectorSide::Left), [vec![Routes, Outliner, SharpEdges, Editor]]);
            assert_eq!(restored.inspector_layout.saved(), app.inspector_layout.saved());
            assert_eq!(restored.joinery_sidebar.saved(), app.joinery_sidebar.saved());
            assert_eq!(restored.cut_list_sidebar.saved(), app.cut_list_sidebar.saved());
        }

        #[test]
        fn design_and_cut_list_layouts_save_and_restore_independently() {
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&ctx, None);
            let model = app.doc.model.clone();
            let mut storage = Storage::default();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let design = (
                app.inspector_layout.dock.clone(),
                app.inspector_layout.left_dock.clone(),
                app.inspector_order,
            );

            // Split Summary into its own area and move Layout under Parts.
            let cut_list = &mut app.cut_list_sidebar;
            assert!(cut_list.dock.as_mut().unwrap().dock(Summary, 0, Side::Bottom, 0));
            cut_list.dock_section(
                Layout,
                InspectorSide::Left,
                DropTarget {
                    pane: 0,
                    side: Side::Center,
                    index: 1,
                    preview: Rect::NOTHING,
                },
            );
            let flushes = storage.flushes;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushes > flushes, "the layout saves without a model edit");
            assert!(!app.project.modified && app.dirty_since.is_none());
            assert_eq!(app.doc.model, model);
            let cut_list = app.cut_list_sidebar.saved();

            let restored_app = restored(&storage);
            assert_eq!(restored_app.cut_list_sidebar.saved(), cut_list);
            assert_eq!(
                areas(&restored_app.cut_list_sidebar),
                [vec![vec![Parts, Layout]], vec![vec![Stock], vec![Summary]]]
            );
            assert_eq!(restored_app.inspector_layout.dock, design.0);
            assert_eq!(restored_app.inspector_layout.left_dock, design.1);
            assert_eq!(restored_app.inspector_order, design.2);

            // A Design change leaves the Cut list layout as it was.
            let dock = app.inspector_layout.dock.as_mut().unwrap();
            assert!(dock.dock(InspectorSection::Joints, 0, Side::Right, 0));
            app.inspector_order = app.inspector_layout.order();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let restored_app = restored(&storage);
            assert_eq!(restored_app.inspector_layout.dock, app.inspector_layout.dock);
            assert_ne!(restored_app.inspector_layout.dock, design.0);
            assert_eq!(restored_app.cut_list_sidebar.saved(), cut_list);
        }
    }
}
