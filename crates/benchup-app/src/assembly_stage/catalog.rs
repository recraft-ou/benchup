//! The catalog is a device preference. Placed hardware owns a copy of its specification.
use super::*;
use benchup_core::assembly::Specification;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::app::assembly_stage) enum Family {
    Lid,
    Door,
    Slides,
    Handles,
    Pins,
    Knobs,
}
use Family::*;
pub(super) const FAMILIES: [Family; 6] = [Lid, Door, Slides, Handles, Knobs, Family::Pins];
impl Family {
    pub(super) fn of(f: &Fitting) -> Self {
        match f.kind {
            Hinge if f.lid => Lid,
            Hinge => Door,
            Slide => Slides,
            Pull if f.knob => Knobs,
            Pull => Handles,
            Kind::Pins => Family::Pins,
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Lid => tr!("assembly.lid"),
            Door => tr!("assembly.door"),
            Slides => label(Slide),
            Knobs => tr!("assembly.knob"),
            Handles => label(Pull),
            Family::Pins => label(Kind::Pins),
        }
    }
    fn tab(self) -> (egui::Atom<'static>, &'static str) {
        let icon = egui::Atom::paint(Vec2::splat(19.), move |ui, args| {
            symbol(
                ui.painter(),
                args.rect.center(),
                18.,
                self.symbol(false),
                Palette::for_ui(ui).ink,
            );
        });
        (icon, self.label())
    }
    pub(super) fn task(self) -> &'static str {
        match self {
            Lid => tr!("assembly.lift"),
            Door => tr!("assembly.swing_door"),
            Slides => tr!("assembly.slide_out"),
            Knobs => tr!("assembly.knob"),
            Handles => tr!("assembly.add_pull"),
            Family::Pins => tr!("assembly.support_shelf"),
        }
    }
    fn dimension(self) -> &'static str {
        match self {
            Lid | Knobs => tr!("app.width"),
            Door => tr!("assembly.lid_open"),
            Slides => tr!("app.length"),
            Handles => tr!("grid_menu.spacing"),
            Family::Pins => tr!("joinery.diameter"),
        }
    }
    pub(super) fn suffix(self) -> &'static str {
        if self == Door { "°" } else { " mm" }
    }
    pub(super) fn kind(self) -> Kind {
        match self {
            Lid | Door => Hinge,
            Slides => Slide,
            Handles | Knobs => Pull,
            Family::Pins => Kind::Pins,
        }
    }
    pub(super) fn symbol(self, alt: bool) -> Symbol {
        if self == Lid {
            Symbol::BoxHinge(alt)
        } else if self == Knobs {
            Symbol::Knob
        } else {
            Symbol::Catalog(self.kind(), alt)
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(in crate::app::assembly_stage) struct Item {
    pub(super) id: u64,
    pub(super) family: Family,
    pub(super) alt: bool,
    pub(super) price: f64,
    size: f64,
    name: String,
    finish: String,
}
impl Item {
    fn stock(id: u64, family: Family, alt: bool, size: f64, price: f64) -> Self {
        Self {
            id,
            family,
            alt,
            price,
            size,
            name: String::new(),
            finish: String::new(),
        }
    }
    pub(super) fn name(&self) -> &str {
        if !self.name.is_empty() {
            return &self.name;
        }
        match self.id {
            KNOB => tr!("assembly.knob"),
            1 => tr!("assembly.box_hinge"),
            2 => tr!("assembly.flat_hinge"),
            3 => tr!("assembly.concealed"),
            4 => tr!("assembly.ball_slide"),
            5 => tr!("assembly.soft_slide"),
            6 => tr!("assembly.straight_pull"),
            7 => tr!("assembly.u_pull"),
            8 => tr!("assembly.cylinder"),
            _ => tr!("common.name"),
        }
    }
    pub(super) fn finish(&self) -> &str {
        if !self.finish.is_empty() {
            return &self.finish;
        }
        match self.id {
            KNOB | 1 | 7 => tr!("assembly.satin"),
            2 | 5 => tr!("assembly.steel"),
            4 => tr!("assembly.zinc"),
            6 => tr!("assembly.matte_black"),
            _ => tr!("assembly.nickel"),
        }
    }
    pub(super) fn detail(&self) -> String {
        format!("{} · {}{}", self.finish(), self.size, self.family.suffix())
    }
    pub(super) fn matches(&self, q: &str) -> bool {
        searchable_selector::matches_query(
            &format!(
                "{} {} {} {}",
                self.family.task(),
                self.family.label(),
                self.name(),
                self.detail()
            ),
            q,
        )
    }
    pub(in crate::app::assembly_stage) fn apply(&self, f: &mut Fitting) {
        let old = f.limit;
        let same = Family::of(f) == self.family;
        f.set_product(self.family.kind(), self.alt);
        f.lid = self.family == Lid;
        f.knob = self.family == Knobs;
        f.unit_price = self.price;
        f.spec = Some(Specification {
            name: self.name().into(),
            finish: self.finish().into(),
            size: self.size,
        });
        f.limit = if f.lid {
            if same { old.clamp(1., 110.) } else { 90. }
        } else {
            f.max_travel()
        };
        if f.kind == Pull {
            f.spacing = if f.knob { 0. } else { self.size };
        }
        if f.kind == Slide {
            f.offset = f.offset.min(self.size * 0.4);
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::app::assembly_stage) struct Catalog {
    pub(super) items: Vec<Item>,
    preferred: [Option<u64>; 5],
    knob_preference: Option<u64>,
    #[serde(default)]
    updated_knobs: bool,
    filter: Option<Family>,
    next: u64,
}
// Outside the user ID sequence. The migration runs only on pre-knob
// catalogs so removing the preset in Settings survives a restart.
const KNOB: u64 = 1 << 32;
pub(in crate::app::assembly_stage) fn restore<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Catalog, D::Error> {
    let mut cat = Catalog::deserialize(d)?;
    if !cat.updated_knobs {
        cat.items.push(Item::stock(KNOB, Knobs, false, 26., 4.5));
        cat.updated_knobs = true;
    }
    Ok(cat)
}
impl Default for Catalog {
    fn default() -> Self {
        Self {
            items: vec![
                Item::stock(1, Lid, false, 30., 6.50),
                Item::stock(2, Lid, true, 30., 4.50),
                Item::stock(3, Door, false, 110., 7.90),
                Item::stock(4, Slides, false, 350., 18.),
                Item::stock(5, Slides, true, 400., 29.),
                Item::stock(6, Handles, true, 128., 8.),
                Item::stock(7, Handles, false, 96., 9.5),
                Item::stock(8, Family::Pins, false, 5., 0.40),
                Item::stock(KNOB, Knobs, false, 26., 4.5),
            ],
            preferred: [None; 5],
            knob_preference: None,
            updated_knobs: true,
            filter: None,
            next: 9,
        }
    }
}
impl Catalog {
    pub(super) fn preference(&mut self, family: Family) -> &mut Option<u64> {
        if family == Knobs {
            &mut self.knob_preference
        } else {
            &mut self.preferred[family as usize]
        }
    }
    pub(super) fn preferred_id(&self, family: Family) -> Option<u64> {
        if family == Knobs {
            self.knob_preference
        } else {
            self.preferred[family as usize]
        }
    }
    pub(in crate::app::assembly_stage) fn preferred(&self, f: &Fitting) -> Option<&Item> {
        let group = Family::of(f);
        let mut choices = self.items.iter().filter(|p| p.family == group);
        choices
            .clone()
            .find(|p| Some(p.id) == self.preferred_id(group))
            .or_else(|| choices.clone().find(|p| p.alt == f.alternate))
            .or_else(|| choices.next())
    }
    fn save(&mut self, mut item: Item) {
        if item.id == 0 {
            item.id = self.next;
            self.next += 1;
            self.items.insert(0, item);
        } else if let Some(existing) = self.items.iter_mut().find(|v| v.id == item.id) {
            *existing = item;
        }
        self.filter = None;
    }
}
pub(in crate::app::assembly_stage) enum Edit {
    Form(Item),
    Delete(Item),
    Reset,
}
impl State {
    pub(in crate::app) fn catalog_editing(&self) -> bool {
        self.catalog_edit.is_some()
    }
}
pub(super) fn search(ui: &mut egui::Ui, query: &mut String, focus: bool) -> egui::Response {
    BenchUpApp::library_search(ui, tr!("assembly.catalog_search"), query, focus)
}
pub(super) fn artwork(
    ui: &mut egui::Ui,
    family: Family,
    alt: bool,
    title: &str,
    sub: &str,
    price: &str,
    chose: bool,
) -> bool {
    let c = Palette::for_ui(ui);
    let (r, res) = hit(ui, vec2(ui.available_width(), 58.), title);
    let p = ui.painter_at(r);
    panel(
        &p,
        r,
        if chose {
            c.accent.gamma_multiply(0.12)
        } else if res.hovered() {
            c.hovered
        } else {
            Color32::TRANSPARENT
        },
        if chose { c.accent } else { c.border },
        8,
    );
    symbol(
        &p,
        r.left_center() + vec2(31., 0.),
        42.,
        family.symbol(alt),
        c.muted,
    );
    let text = r.left_center() + vec2(60., 0.);
    let price_width = if price.is_empty() {
        4.
    } else {
        p.layout_no_wrap(price.into(), FontId::proportional(12.), c.ink)
            .size()
            .x
            + 18.
    };
    let body = p.with_clip_rect(Rect::from_min_max(r.min, r.max - vec2(price_width, 0.)));
    txt(
        &body,
        text - vec2(0., 9.),
        Align2::LEFT_CENTER,
        title,
        13.,
        c.ink,
    );
    txt(
        &body,
        text + vec2(0., 10.),
        Align2::LEFT_CENTER,
        sub,
        11.5,
        c.muted,
    );
    txt(
        &p,
        r.right_center() - vec2(10., 0.),
        Align2::RIGHT_CENTER,
        price,
        12.,
        c.ink,
    );
    res.on_hover_text(format!("{title}\n{sub}")).clicked()
}
impl BenchUpApp {
    pub(in crate::app) fn hardware_settings(&mut self, ui: &mut egui::Ui) {
        let curr = &self.general_settings.stock.currency;
        let a = &mut self.assembly;
        ui.text_weak(tr!("assembly.catalog_note"));
        ui.separator();
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2((w - 118.).max(100.), 32.), |ui| {
                search(ui, &mut a.options.catalog_query, false)
            });
            if primary_button(ui, &format!("+ {}", tr!("common.add")), true).clicked() {
                let family = a.options.catalog.filter.unwrap_or(Lid);
                let mut item = Catalog::default()
                    .items
                    .into_iter()
                    .find(|x| x.family == family)
                    .unwrap();
                item.finish = item.finish().to_owned();
                item.id = 0;
                a.catalog_edit = Some(Edit::Form(item));
            }
        });
        let cat = &mut a.options.catalog;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.spacing_mut().button_padding.x = 8.;
            ui.selectable_value(&mut cat.filter, None, tr!("shaping.both"));
            for family in FAMILIES {
                ui.selectable_value(&mut cat.filter, Some(family), family.tab());
            }
        });
        ui.spacing_mut().item_spacing.y = 2.;
        let mut table = InspectorTable::new(
            w,
            [
                Column::flex(3.),
                Column::flex(1.),
                Column::flex(1.),
                Column::fixed(79.),
            ],
        )
        .row_height(42.);
        table.header(
            ui,
            [
                tr!("app.model"),
                tr!("cutting_view.size"),
                tr!("time_estimates.price"),
                "",
            ],
        );
        let mut found = false;
        for item in cat.items.iter().filter(|it| {
            cat.filter.is_none_or(|f| f == it.family) && it.matches(&a.options.catalog_query)
        }) {
            found = true;
            let mut edit = false;
            table.row(ui, item.id, |col, cell| match col {
                0 => {
                    edit |= row(
                        cell,
                        item.family.symbol(item.alt),
                        item.name(),
                        item.finish(),
                    );
                }
                1 => {
                    cell.text_label(format!("{}{}", item.size, item.family.suffix()));
                }
                2 => {
                    cell.text_label(cost(curr, item.price));
                }
                _ => {
                    cell.horizontal(|ui| {
                        for (icon, tip, delete) in [
                            ("rename", tr!("app.edit"), false),
                            ("delete", tr!("common.delete"), true),
                        ] {
                            let (r, res) = hit(ui, Vec2::splat(26.), tip);
                            let c = Palette::for_ui(ui);
                            if res.hovered() {
                                ui.painter().rect_filled(r, 6, c.hovered);
                            }
                            icons::line_icon(
                                ui.painter(),
                                r.center(),
                                icon,
                                if delete { c.accent } else { c.muted },
                            );
                            if res.on_hover_text(tip).clicked() {
                                if delete {
                                    a.catalog_edit = Some(Edit::Delete(item.clone()))
                                } else {
                                    edit = true;
                                }
                            }
                        }
                    });
                }
            });
            if edit {
                let mut copy = item.clone();
                copy.name = item.name().into();
                copy.finish = item.finish().into();
                a.catalog_edit = Some(Edit::Form(copy))
            }
        }
        if !found {
            ui.text_weak(tr!("assembly.no_models"));
        }
    }
    pub(in crate::app) fn hardware_restore_button(&mut self, ui: &mut egui::Ui) {
        let a = &mut self.assembly;
        if ui.button(tr!("assembly.restore")).clicked() {
            a.catalog_edit = Some(Edit::Reset);
        }
    }

    pub(in crate::app) fn hardware_settings_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut edit) = self.assembly.catalog_edit.take() else {
            return;
        };
        let mut cancel = false;
        let mut save = false;
        let mut valid = true;
        let code = currency::code(&self.general_settings.stock.currency);
        let response = Modal::new("hardware_catalog_item", 740.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(match &edit {
                    Edit::Form(i) if i.id == 0 => tr!("assembly.add_model"),
                    Edit::Form(_) => tr!("assembly.edit_model"),
                    Edit::Delete(_) => tr!("assembly.delete_model"),
                    Edit::Reset => tr!("assembly.restore"),
                });
            });
            modal.body(|ui| match &mut edit {
                Edit::Form(p) => {
                    ui.horizontal_wrapped(|ui| {
                        for family in FAMILIES {
                            if ui
                                .selectable_value(&mut p.family, family, family.tab())
                                .changed()
                            {
                                let init = Catalog::default()
                                    .items
                                    .into_iter()
                                    .find(|v| v.family == family)
                                    .unwrap();
                                p.size = init.size;
                                p.alt = init.alt;
                            }
                        }
                    });
                    ui.add_space(10.);
                    ui.columns(2, |cols| {
                        let ui = &mut cols[1];
                        ui.text_label(tr!("common.name"));
                        ui.add(
                            egui::TextEdit::singleline(&mut p.name)
                                .desired_width(f32::INFINITY)
                                .char_limit(48),
                        );
                        ui.text_label(tr!("design.finish"));
                        ui.add(
                            egui::TextEdit::singleline(&mut p.finish)
                                .desired_width(f32::INFINITY)
                                .char_limit(40),
                        );
                        let mut f = Fitting::default();
                        p.apply(&mut f);
                        let range = f.size_range();
                        number(
                            ui,
                            p.family.dimension(),
                            &mut p.size,
                            *range.start(),
                            *range.end(),
                            p.family.suffix(),
                        );
                        number(
                            ui,
                            &tr!("estimate_pdf.unit_price", code),
                            &mut p.price,
                            0.,
                            1e7,
                            "",
                        );
                        valid = !p.name.trim().is_empty()
                            && !p.finish.trim().is_empty()
                            && range.contains(&p.size);
                        p.apply(&mut f);
                        self.assembly.catalog_preview.product(
                            &mut cols[0],
                            &self.doc.model,
                            &f,
                            &self.general_settings.stock.currency,
                            &mut self.assembly.options.product_view,
                            &self.general_settings,
                        );
                    });
                }
                Edit::Delete(p) => {
                    ui.label(p.name());
                    ui.text_weak(tr!("assembly.catalog_note"));
                }
                Edit::Reset => {
                    ui.label(tr!("assembly.reset_warning"));
                }
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
                save = primary_button(
                    ui,
                    match edit {
                        Edit::Form(_) => tr!("common.save"),
                        Edit::Delete(_) => tr!("common.delete"),
                        Edit::Reset => tr!("assembly.restore"),
                    },
                    valid,
                )
                .clicked();
            });
        });
        let a = &mut self.assembly;
        if save {
            let cat = &mut a.options.catalog;
            match edit {
                Edit::Form(item) => cat.save(item),
                Edit::Delete(item) => cat.items.retain(|x| x.id != item.id),
                Edit::Reset => *cat = Catalog::default(),
            }
            a.options.catalog_query.clear();
        } else if !cancel && !response.should_close() {
            a.catalog_edit = Some(edit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn square_knob_owns_one_hole_and_migrates_once() {
        let mut options = serde_json::to_value(Options::default()).unwrap();
        let cat = options["catalog"].as_object_mut().unwrap();
        cat.remove("updated_knobs");
        cat["items"].as_array_mut().unwrap().pop();
        let mut options: Options = serde_json::from_value(options).unwrap();
        let item = options.catalog.items.pop().unwrap();
        assert_eq!(item.family, Knobs);
        let mut model =
            crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
                .unwrap()
                .model;
        let mut f = options.fitting(346, Pull);
        item.apply(&mut f);
        f.front = Fitting::TOP;
        let key = model.set_fitting(None, Some(f)).unwrap();
        assert_eq!(model.fittings[&key].holes.len(), 1);
        let mut moved = model.fittings[&key].clone();
        moved.handle_position = Some([HandleAxis::Center(50.), HandleAxis::Center(0.)]);
        model.set_fitting(Some(key), Some(moved)).unwrap();
        assert_eq!(model.drills().len(), 1);
        model.set_fitting(Some(key), None).unwrap();
        assert!(model.drills().is_empty());
        let saved = serde_json::to_value(&options).unwrap();
        assert_eq!(serde_json::from_value::<Options>(saved).unwrap(), options);
    }

    #[test]
    fn catalog_edits_leave_placed_prices_and_drill_patterns_intact() {
        let mut m =
            crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
                .unwrap()
                .model;
        let mut catalog = Catalog::default();
        let mut item = Item::stock(0, Lid, false, 36., 9.25);
        item.name = "Custom".into();
        item.finish = "Oak".into();
        catalog.save(item);
        let mut f = Fitting {
            part: 346,
            ..Default::default()
        };
        catalog.items[0].apply(&mut f);
        f.lid_edge(&m, 0);
        let id = m.set_fitting(None, Some(f)).unwrap();
        let before = m.fittings[&id].layout(&m).unwrap().bores;
        assert!((before[1].center.x - before[0].center.x - 0.024).abs() < 1e-6);
        let mut edited = catalog.items[0].clone();
        edited.size = 26.;
        edited.price = 1.;
        catalog.save(edited);
        assert_eq!(catalog.items.len(), 10);
        catalog.items.remove(0);
        let m: Model = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(m.fittings[&id].product(), "Custom");
        assert_eq!(m.fittings[&id].layout(&m).unwrap().bores, before);
        assert_eq!(m.hardware_cost(&BTreeSet::new()), 18.50);
        assert_eq!(lines(&m, &BTreeSet::new())[0].0, "Custom · Oak · 36 mm");
        let legacy: Fitting = serde_json::from_str(r#"{"part":346,"lid":true}"#).unwrap();
        assert_eq!(legacy.size(), 30.);
    }
}

// Use the same illustrations at all three scales (menu, catalog and preview).
pub(super) fn metal_art(p: &egui::Painter, at: Pos2, size: f32, kind: Kind, alt: bool) {
    let k = size / 96.;
    let pt = |x, y| at + vec2(x, y) * k;
    let steel = Color32::from_rgb(184, 194, 204);
    let dark = Color32::from_rgb(79, 86, 94);
    let light = Color32::from_rgb(232, 237, 241);
    let brass = Color32::from_rgb(220, 167, 97);
    let poly = |points: &[(f32, f32)], fill| {
        p.add(egui::Shape::convex_polygon(
            points.iter().map(|&(x, y)| pt(x, y)).collect(),
            fill,
            Stroke::new(k, dark),
        ));
    };
    match kind {
        Hinge => {
            for (x, y) in [(-45., 6.), (3., -4.)] {
                poly(
                    &[
                        (x, y),
                        (x + 14., y - 15.),
                        (x + 37., y - 6.),
                        (x + 21., y + 11.),
                    ],
                    steel,
                );
                p.circle_filled(pt(x + 16., y - 2.), k * 3., dark);
            }
            poly(&[(-26., -8.), (9., 7.), (9., 20.), (-26., 5.)], dark);
            poly(&[(-26., -8.), (-13., -17.), (23., -3.), (9., 7.)], light);
            poly(&[(9., 7.), (23., -3.), (23., 10.), (9., 20.)], steel);
        }
        Slide => {
            for y in [-10., 10.] {
                poly(
                    &[(-43., y), (42., y - 15.), (42., y - 3.), (-43., y + 12.)],
                    steel,
                );
                p.line_segment(
                    [pt(-39., y + 6.), pt(39., y - 8.)],
                    Stroke::new(6. * k, dark),
                );
                p.line_segment(
                    [pt(-20., y + 2.), pt(43., y - 9.)],
                    Stroke::new(2. * k, light),
                );
            }
        }
        Pull => {
            let fill = if alt {
                Color32::from_rgb(83, 85, 92)
            } else {
                brass
            };
            for (shift, color) in [(2., dark), (-1., fill)] {
                p.add(egui::Shape::line(
                    vec![
                        pt(-32. + shift, 22.),
                        pt(-32. + shift, 3. + shift),
                        pt(32. + shift, -19. + shift),
                        pt(32. + shift, 1.),
                    ],
                    Stroke::new(10. * k, color),
                ));
            }
            p.line_segment([pt(-36., -2.), pt(34., -26.)], Stroke::new(1.6 * k, light));
        }
        Kind::Pins => {
            for x in [-37., 1.] {
                let y = -x * 0.21;
                let color = if alt { brass } else { steel };
                p.line_segment([pt(x, y), pt(x + 18., y - 7.)], Stroke::new(9. * k, color));
                p.line_segment(
                    [pt(x + 14., y - 5.), pt(x + 32., y - 12.)],
                    Stroke::new(19. * k, color),
                );
                p.circle_filled(pt(x + 32., y - 12.), 7. * k, dark);
                p.line_segment(
                    [pt(x + 11., y - 12.), pt(x + 25., y - 17.)],
                    Stroke::new(2. * k, light),
                );
            }
        }
    }
}
