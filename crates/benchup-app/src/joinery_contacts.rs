//! Navigation data derived from stock in the active editing context.
use super::*;

#[derive(Clone, Default)]
pub(super) struct Locations {
    pub labels: BTreeMap<u64, (bool, bool)>,
}
pub(super) fn location_label((front, left): (bool, bool)) -> String {
    let y = if front {
        tr!("core.camera.front")
    } else {
        tr!("core.camera.back")
    };
    let x = if left {
        tr!("core.camera.left")
    } else {
        tr!("core.camera.right")
    };
    format!("{} · {}", y, x)
}
impl BenchUpApp {
    pub(super) fn joint_locations(&mut self, ctx: &egui::Context) -> std::sync::Arc<Locations> {
        let stamp = (self.document_revision(ctx), self.doc.model.edit_context);
        type Entry = ((u64, Option<u64>), std::sync::Arc<Locations>);
        let id = egui::Id::unique("joinery_stock_locations");
        if let Some((_, locations)) = ctx
            .data(|d| d.get_temp::<Entry>(id))
            .filter(|e| e.0 == stamp)
        {
            return locations;
        }
        let model = &self.doc.model;
        let mut bounds = BTreeMap::new();
        let mut centers = Vec::new();
        for (&id, c) in &model.connections {
            if !matches!(c.operation, ConnectionOperation::Joinery(_)) || !joint_in_view(model, c) {
                continue;
            }
            let [a, b] = c.members.map(|id| {
                *bounds
                    .entry(id)
                    .or_insert_with(|| model.selection_bounds(&[id].into_iter().collect()))
            });
            if let (Some((a0, a1)), Some((b0, b1))) = (a, b) {
                centers.push((id, (a0.max(b0) + a1.min(b1)) * 0.5));
            }
        }
        let mut result = Locations::default();
        if let Some((lo, hi)) = bounds
            .values()
            .flatten()
            .copied()
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
        {
            let mid = (lo + hi) * 0.5;
            for (id, p) in centers {
                result.labels.insert(id, (p.y <= mid.y, p.x <= mid.x));
            }
        }
        let result = std::sync::Arc::new(result);
        ctx.data_mut(|d| d.insert_temp(id, (stamp, result.clone())));
        result
    }

    pub(in crate::app) fn cached_contact_count(&self) -> Option<usize> {
        self.joinery_dialog.contacts.as_ref()
            .filter(|cache| !self.document_model_dirty && cache.stamp == (self.document_model.revision(), self.doc.model.edit_context))
            .map(|cache| cache.contacts.len())
    }

    fn refresh_contacts(&mut self, ctx: &egui::Context) {
        let stamp = (self.document_revision(ctx), self.doc.model.edit_context);
        if self.joinery_dialog.contacts.as_ref().is_none_or(|cache| cache.stamp != stamp) {
            let model = &self.doc.model;
            let mut stock: Vec<_> = model
                .objects
                .iter()
                .filter(|(id, p)| {
                    model.entity_in_context(**id) == Some(**id)
                        && !model.is_hidden(**id)
                        && !p
                            .entities
                            .iter()
                            .any(|child| model.objects.contains_key(child))
                })
                .filter_map(|(&id, _)| {
                    model
                        .selection_bounds(&[id].into_iter().collect())
                        .map(|(lo, hi)| (lo, hi, id))
                })
                .collect();
            stock.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
            const CONTACT_TOLERANCE: f64 = 1e-7;
            let mut contacts = Vec::new();
            for (i, &(lo, hi, a)) in stock.iter().enumerate() {
                for &(l, h, b) in &stock[i + 1..] {
                    if l.x - hi.x > CONTACT_TOLERANCE {
                        break;
                    }
                    let span = (hi.min(h) - lo.max(l)).min_element();
                    if span < -CONTACT_TOLERANCE || model.has_joinery_between([a, b]) {
                        continue;
                    }
                    let stock = model.prepare_joinery([a, b]).ok();
                    if stock.is_none_or(|stock| stock.has_face_contact())
                        && let Some(extension) = model.touching_joinery_extension([a, b])
                    {
                        let members = if extension.member == a { [a, b] } else { [b, a] };
                        contacts.push(Contact { members, needs_overlap: true });
                    } else if stock.is_some() {
                        contacts.push(Contact { members: [a, b], needs_overlap: false });
                    }
                }
            }
            self.joinery_dialog.contacts = Some(ContactList {
                stamp,
                contacts,
                matching: None,
            });
            ctx.request_repaint();
        }
    }

    pub(in crate::app) fn stage_contacts(&mut self, ui: &mut egui::Ui) {
        self.refresh_contacts(ui.ctx());
        let candidates = &self.joinery_dialog.contacts.as_ref().unwrap().contacts;
        if candidates.is_empty() {
            ui.add(crate::natural_text::Label::new(RichText::new(tr!("joinery.no_contacts")).weak()).wrap());
            return;
        }
        const SCROLL_KEY: &str = "joinery_stage/contacts/footer_rows";
        let area = egui::ScrollArea::vertical()
            .id_salt(SCROLL_KEY)
            .max_height(ui.available_height())
            .min_scrolled_height(0.)
            .auto_shrink([false, true]);
        let query = self.joinery.contacts_search.trim().to_lowercase();
        let list = sidebar::restored_scroll_area(ui, SCROLL_KEY, area).show(ui, |ui| {
            let mut picked = None;
            for &contact in candidates {
                let names = contact.members
                    .map(|id| stage_board_name(&self.doc.model, id))
                    .join(" → ");
                if !query.is_empty() && !names.to_lowercase().contains(&query) {
                    continue;
                }
                let row = ui.button(names);
                if row.hovered() {
                    self.outliner_hover.extend(contact.members);
                }
                if row.clicked() {
                    picked = Some(contact);
                }
            }
            picked
        });
        sidebar::remember_scroll(ui.ctx(), SCROLL_KEY, list.state.clamped_offset());
        if let Some(Contact { members, needs_overlap }) = list.inner {
            if needs_overlap {
                self.joinery.reverse = members[0] > members[1];
            }
            self.selected = members.into_iter().collect();
            self.set_tool(Tool::Select);
            self.connection_sidebar_selection(ui.ctx());
            sidebar::set_section_open(ui.ctx(), "joinery_stage/editor", true);
            self.focus_stage_joint(ui.ctx());
        }
    }
}

pub(super) struct ContactList {
    stamp: (u64, Option<u64>),
    contacts: Vec<Contact>,
    matching: Option<MatchingContacts>,
}

#[derive(Clone, Copy)]
struct Contact {
    members: [u64; 2],
    needs_overlap: bool,
}

struct MatchingContacts {
    members: [u64; 2],
    axis: usize,
    face_contact: bool,
    pairs: Vec<[u64; 2]>,
}

/// Match rectangular boards by ordered stock dimensions and relative position
/// in machining coordinates. A reversed insertion direction is equivalent.
fn rectangular_pair(model: &Model, pair: [u64; 2], axis: usize) -> Option<[[i64; 3]; 3]> {
    if axis >= 3 { return None; }
    let frame = model.joinery_frame(pair[0]).ok()?;
    let mut centers = [DVec3::ZERO; 2];
    let mut key = [[0; 3]; 3];
    let microns = |v: DVec3| v.to_array().map(|x| (x * 1e6).round() as i64);
    for (i, id) in pair.into_iter().enumerate() {
        let (lo, hi) = frame.bounds(model, id)?;
        let ids = model.selection_vertices(&[id].into_iter().collect());
        let mut corners = BTreeSet::new();
        for vertex in ids {
            let p = frame.local(model.vertices[&vertex].position);
            let delta = (p - lo).abs().min((p - hi).abs());
            if delta.max_element() > 1e-7 {
                return None;
            }
            corners.insert(microns(p - lo));
        }
        if corners.len() != 8 {
            return None;
        }
        centers[i] = (lo + hi) * 0.5;
        key[i] = microns(hi - lo);
    }
    let mut diff = centers[1] - centers[0];
    diff[axis] = diff[axis].abs();
    key[2] = microns(diff);
    Some(key)
}

impl BenchUpApp {
    /// Contacts have no machining order. Match each pair at most once and
    /// retain the order that puts the same stock in the same role.
    pub(super) fn matching_contacts(&mut self, ctx: &egui::Context, members: [u64; 2], axis: usize) -> Vec<Peer> {
        self.refresh_contacts(ctx);
        let contacts = self.joinery_dialog.contacts.as_mut().unwrap();
        let model = &self.doc.model;
        let face_contact = self.joinery.settings.kind.supports_face_contact();
        if contacts.matching.as_ref().is_none_or(|m| (m.members, m.axis, m.face_contact) != (members, axis, face_contact)) {
            let mut pairs = Vec::new();
            if let Some(shape) = rectangular_pair(model, members, axis) {
                for contact in &contacts.contacts {
                    let [a, b] = contact.members;
                    if (contact.needs_overlap && !face_contact) || members == [a, b] || members == [b, a]
                        || model.selection_protected(&BTreeSet::from([a, b]))
                    {
                        continue;
                    }
                    if let Some(pair) = [[a, b], [b, a]].into_iter()
                        .find(|&pair| rectangular_pair(model, pair, axis) == Some(shape))
                    {
                        pairs.push(pair);
                    }
                }
            }
            contacts.matching = Some(MatchingContacts { members, axis, face_contact, pairs });
        }
        contacts.matching.as_ref().unwrap().pairs.iter().copied().map(Peer::Create).collect()
    }

    pub(super) fn matching_joints(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        connection: &Connection,
    ) -> Vec<u64> {
        let stamp = (self.document_revision(ctx), self.doc.model.edit_context, id);
        type Entry = ((u64, Option<u64>, u64), Vec<u64>);
        let key = egui::Id::unique("joinery_matching_stock");
        if let Some((_, ids)) = ctx
            .data(|d| d.get_temp::<Entry>(key))
            .filter(|e| e.0 == stamp)
        {
            return ids;
        }
        let model = &self.doc.model;
        let mut ids = Vec::new();
        if let ConnectionOperation::Joinery(s) = &connection.operation
            && let Some(shape) = rectangular_pair(model, connection.members, s.depth_axis)
        {
            for (&other, c) in &model.connections {
                if other == id
                    || c.operation != connection.operation
                    || !c
                        .members
                        .iter()
                        .all(|&m| model.entity_in_context(m) == Some(m) && !model.is_hidden(m))
                    || model.selection_protected(&c.members.into_iter().collect())
                {
                    continue;
                }
                if rectangular_pair(model, c.members, s.depth_axis) == Some(shape) {
                    ids.push(other);
                }
            }
        }
        ctx.data_mut(|d| d.insert_temp(key, (stamp, ids.clone())));
        ids
    }
}

/// A second apron on the same post belongs in the close-up only when its joint
/// meets the selected joint. Distant connections remain in the locator.
pub(in crate::app) fn adjoining_boards(stock: &Model, members: [u64; 2]) -> BTreeSet<u64> {
    let Some((lo, hi)) = meeting_bounds(stock, members) else {
        return BTreeSet::new();
    };
    let span = (hi - lo).length();
    stock
        .connections
        .values()
        .filter_map(|c| {
            if !matches!(c.operation, ConnectionOperation::Joinery(_))
                || !c.members.contains(&members[1])
            {
                return None;
            }
            let id = *c.members.iter().find(|id| !members.contains(id))?;
            if stock.is_hidden(id) {
                return None;
            }
            let (l, h) = meeting_bounds(stock, c.members)?;
            let gap = (lo - h).max(l - hi).max(DVec3::ZERO).length();
            (gap < span * 0.4).then_some(id)
        })
        .collect()
}

fn meeting_bounds(stock: &Model, pair: [u64; 2]) -> Option<(DVec3, DVec3)> {
    let [a, b] = pair.map(|id| stock.selection_bounds(&[id].into_iter().collect()));
    let (a, b) = (a?, b?);
    let (lo, hi) = (a.0.max(b.0), a.1.min(b.1));
    ((hi - lo).min_element() >= 0.).then_some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt;

    fn tool_tote() -> BenchUpApp {
        let doc = crate::project_files::decode(include_bytes!("../../../assets/start/tool-tote.bup"))
            .unwrap();
        BenchUpApp::with_document(doc, None, true)
    }

    #[test]
    fn tool_tote_lists_flush_contacts_without_a_wood_joint() {
        let mut app = tool_tote();
        let ctx = egui::Context::default();
        app.refresh_contacts(&ctx);
        let contacts = &app.joinery_dialog.contacts.as_ref().unwrap().contacts;
        assert_eq!(
            contacts.iter().filter(|contact| contact.needs_overlap)
                .map(|contact| contact.members).collect::<BTreeSet<_>>(),
            BTreeSet::from([
                [505, 345], [505, 399], // Long divider to handle supports.
                [559, 505], [612, 505], // Short dividers to long divider.
                [559, 292], [612, 292], // Short dividers to side panel.
                [345, 79], [399, 79],   // Handle supports to base.
            ]),
        );
    }

    #[test]
    fn tool_tote_divider_dovetail_validates_length_and_preserves_the_side_panel_joints() {
        let mut app = tool_tote();
        let ctx = egui::Context::default();
        let members = [559, 292];
        let existing = app.doc.model.connections.clone();
        app.selected = BTreeSet::from(members);
        app.open_joinery(&ctx);
        app.joinery.reverse = true;
        app.joinery.create_overlap = true;
        app.joinery.settings = JointSettings {
            kind: JointKind::Dovetail,
            depth_axis: 0,
            width_axis: 1,
            dovetail_width: Some(0.059),
            dovetail_length: Some(0.020),
            dovetail_pin_width: 0.0001,
            taper_degrees: 10.,
            ..Default::default()
        };
        let render = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| app.wood_joinery_contents(ui));
        };

        render(&mut app);
        let settings = &app.joinery.settings;
        assert_eq!((settings.depth_axis, settings.width_axis), (1, 2));
        assert_eq!(settings.dovetail_length, Some(0.020));
        let preview = app.joinery_dialog.preview.as_ref().unwrap();
        assert_eq!(
            preview.result.as_ref().err().map(String::as_str),
            Some(tr!("joinery.tail_length_exceeds_overlap")),
        );

        app.joinery.settings.dovetail_length = Some(0.012);
        render(&mut app);
        let preview = app.joinery_dialog.preview.as_ref().unwrap();
        assert!(preview.result.is_ok(), "{:?}", preview.result.as_ref().err());
        assert!(app.active_defect(members).is_none());
        assert!(app.apply_joint_preview(&ctx));
        assert!(app.doc.model.has_joinery_between(members));
        assert_eq!(app.doc.model.connections.len(), existing.len() + 1);
        for (id, joint) in existing {
            assert_eq!(app.doc.model.connections[&id], joint);
        }
        assert!(app.doc.model.evaluate_joinery().errors.is_empty());

        app.refresh_contacts(&ctx);
        let contacts = &app.joinery_dialog.contacts.as_ref().unwrap().contacts;
        assert!(!contacts.iter().any(|contact| contact.members == members));
        assert!(contacts.iter().any(|contact| contact.members == [612, 292]));
        assert!(contacts.iter().any(|contact| contact.members == [559, 505]));
    }
}
