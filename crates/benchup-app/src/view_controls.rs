use super::*;
use crate::inspector_table::{Column, InspectorTable, inspector_field};
use benchup_core::{
    AngleUnit, AreaUnit, FaceStyle, LengthFormat, LengthUnit, UnitSettings, VolumeUnit, tr,
    units::MAX_DECIMAL_PLACES,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::app) enum DisplayMenuTab {
    #[default]
    Style,
    Camera,
    Environment,
}

impl DisplayMenuTab {
    const ALL: [Self; 3] = [Self::Style, Self::Camera, Self::Environment];

    fn label(self) -> &'static str {
        match self {
            Self::Style => tr!("view_controls.style"),
            Self::Camera => tr!("view_controls.camera"),
            Self::Environment => tr!("sidebar.environment"),
        }
    }

    fn scroll_key(self) -> &'static str {
        match self {
            Self::Style => "viewport/display/style",
            Self::Camera => "viewport/display/camera",
            Self::Environment => "viewport/display/environment",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewportMenu {
    Fit,
    Snap,
    Paint,
    Grid,
    Units,
    Display,
    Tags,
}

#[derive(Clone, Copy, Default)]
struct ViewportMenus {
    hovered: Option<ViewportMenu>,
    transient: Option<ViewportMenu>,
    preview: bool,
    close_at: Option<f64>,
}

impl ViewportMenu {
    fn available(self, app: &BenchUpApp) -> bool {
        match self {
            Self::Tags | Self::Paint => app.main_section == MainSection::Design,
            Self::Snap => app.main_section == MainSection::Design || app.drilling()
                || (app.main_section == MainSection::Assembly && app.assembly.positioning()),
            Self::Fit | Self::Grid | Self::Units | Self::Display => true,
        }
    }

    fn button(self, ui: &mut egui::Ui, enabled: bool, selected: bool) -> egui::Response {
        let (label, icon) = match self {
            Self::Fit => (tr!("view_controls.camera"), "fit"),
            Self::Snap => (tr!("app.snapping"), "magnet"),
            Self::Paint => (tr!("view_controls.color"), "paint"),
            Self::Grid => (tr!("sidebar.grid"), "grid"),
            Self::Units => (tr!("sidebar.units"), "units"),
            Self::Display => (tr!("sidebar.display"), "display"),
            Self::Tags => (tr!("sidebar.tags"), "tags"),
        };
        let colors = ControlPalette::for_ui(ui);
        let ink = if selected { colors.ink } else { colors.muted };
        let icon = egui::Atom::paint(egui::vec2(18., 18.), move |ui, args| {
            if self == Self::Paint {
                icons::rail_tool(ui.painter(), args.rect, Tool::Paint, ink);
            } else {
                icons::line_icon(ui.painter(), args.rect.center(), icon, ink);
            }
        });
        let tooltip = if self == Self::Paint {
            tr!("view_controls.choose_how_to_paint_and_a_paint_color")
        } else {
            label
        };
        ui.add_enabled(
            enabled,
            egui::Button::new((icon, icons::dropdown_atom(ink)))
                .min_size(egui::vec2(if self == Self::Snap { 48. } else { 0. }, 32.))
                .selected(selected),
        )
        .accessible_name(label)
        .on_hover_text(tooltip)
    }
}

impl ViewportMenus {
    fn id() -> egui::Id {
        egui::Id::unique("viewport_menus")
    }

    fn show(
        &mut self,
        ui: &egui::Ui,
        app: &mut BenchUpApp,
        buttons: &[(ViewportMenu, egui::Response)],
        mut active: Option<ViewportMenu>,
    ) -> Option<ViewportMenu> {
        let ctx = ui.ctx();
        let (pointer, can_hover, held, now) = ctx.input(|i| {
            let held = i.pointer.any_down() || i.any_touches();
            (
                i.pointer.hover_pos(),
                i.focused && !held && !i.pointer.any_released() && !i.key_pressed(Key::Escape),
                held,
                i.time,
            )
        });
        let hovered = buttons.iter().find(|(_, button)| {
            button.enabled() && pointer.is_some_and(|p| button.interact_rect.contains(p))
        });
        // Track entry even while pressed or dismissed. Escape and click-to-close must
        // not reopen the menu until the pointer leaves and re-enters the trigger.
        let was_hovered = std::mem::replace(&mut self.hovered, hovered.map(|(menu, _)| *menu));
        let previous = active;
        active = active.filter(|menu| menu.available(app));
        let clicked = buttons
            .iter()
            .find(|(_, button)| button.enabled() && button.clicked());
        if let Some(&(menu, _)) = clicked {
            // A first click confirms a hover preview. A second click toggles it off.
            active = (self.preview || active != Some(menu)).then_some(menu);
            self.preview = false;
        } else if can_hover
            && self.hovered != was_hovered
            && let Some((menu, button)) = hovered
            && button.hovered()
            && active != Some(*menu)
        {
            active = Some(*menu);
            self.preview = true;
            // egui measures a newly opened popup in an invisible pass. Finish that
            // pass now so there is no empty frame between adjacent menus.
            ctx.request_discard("Measure viewport menu on hover");
        }
        if previous != active {
            self.close_at = None;
            if let Some((_, button)) = buttons.iter().find(|(menu, _)| Some(*menu) == previous) {
                egui::Popup::close_id(ctx, egui::Popup::default_response_id(button));
            }
        }
        let (menu, button) = buttons.iter().find(|(menu, _)| Some(*menu) == active)?;
        let popup_id = egui::Popup::default_response_id(button);
        // Combo boxes and color pickers live on separate egui popup layers.
        let nested = ctx
            .pointer_interact_pos()
            .and_then(|pos| ctx.layer_id_at(pos))
            .is_some_and(|layer| layer.id != popup_id && egui::Popup::is_id_open(ctx, layer.id));
        if !self.preview
            || held
            || self.hovered == active
            || nested
            || app_menu::pointer_in_menu(ctx, popup_id, pointer)
        {
            self.close_at = None;
        } else {
            let deadline = *self
                .close_at
                .get_or_insert(now + app_menu::MENU_LEAVE_DELAY.as_secs_f64());
            if now >= deadline {
                egui::Popup::close_id(ctx, popup_id);
                ctx.request_repaint();
                return None;
            }
            ctx.request_repaint_after(Duration::from_secs_f64(deadline - now));
        }
        let behavior = if nested || clicked.is_some() {
            egui::PopupCloseBehavior::IgnoreClicks
        } else {
            egui::PopupCloseBehavior::CloseOnClickOutside
        };
        let popup = crate::menu::popup(button).close_behavior(behavior);
        // Reserve egui's single memory slot for child pickers in the settings and paint menus.
        let popup = if matches!(menu, ViewportMenu::Fit | ViewportMenu::Snap) {
            popup.open_memory((previous != active).then_some(egui::SetOpenCommand::Bool(true)))
        } else {
            popup.open(true)
        };
        let shown = app.show_viewport_menu(ui, *menu, popup)?;
        if shown.response.should_close() {
            ctx.request_repaint();
            return None;
        }
        active
    }
}

impl BenchUpApp {
    pub(in crate::app) fn viewport_menu_open(&self, ctx: &egui::Context) -> bool {
        (self.tags_menu_open && ViewportMenu::Tags.available(self))
            || self.display_menu_open
            || self.units_menu_open
            || self.grid_menu_open
            || ctx
                .data(|d| d.get_temp::<ViewportMenus>(ViewportMenus::id()))
                .and_then(|state| state.transient)
                .is_some_and(|menu| menu.available(self))
    }

    pub(in crate::app) fn viewport_menus(&mut self, ui: &mut egui::Ui) {
        use ViewportMenu::*;
        let id = ViewportMenus::id();
        let mut state = ui
            .data(|d| d.get_temp::<ViewportMenus>(id))
            .unwrap_or_default();
        let active = if self.tags_menu_open {
            Some(Tags)
        } else if self.display_menu_open {
            Some(Display)
        } else if self.units_menu_open {
            Some(Units)
        } else if self.grid_menu_open {
            Some(Grid)
        } else {
            state.transient
        };

        // Resolve all triggers before drawing a popup so switching in either direction
        // never paints the previous menu underneath the new one.
        // The viewport toolbar lays out controls from right to left.
        let buttons = [Fit, Snap, Paint, Grid, Units, Display, Tags].map(|menu| {
            let enabled = menu.available(self);
            let selected =
                enabled && (active == Some(menu) || (menu == Paint && self.tool == Tool::Paint));
            let response = menu.button(ui, enabled, selected);
            if matches!(menu, Fit | Tags) {
                ui.separator();
            }
            (menu, response)
        });
        let selected = self.variables_menu_open && self.main_section == MainSection::Design;
        let label = tr!("pv.constraints");
        let fx = ui.add_enabled(
            self.main_section == MainSection::Design && !self.project.blocked(),
            egui::Button::new(egui::RichText::new(format!("ƒx  {label}")).size(13.).semibold()).selected(selected).min_size(egui::vec2(0.,32.)),
        ).accessible_name(tr!("pv.title")).on_hover_text(tr!("pv.title"));
        let active = if fx.clicked() {
            self.toggle_constraints(ui.ctx());
            None
        } else {
            state.show(ui, self, &buttons, active)
        };
        state.preview &= active.is_some();
        if active != Some(Tags) {
            self.tag_rename = None;
        }
        // Hover alone must never write an open menu into inspector preferences.
        let confirmed = active.filter(|_| !state.preview);
        self.tags_menu_open = confirmed == Some(Tags);
        self.display_menu_open = confirmed == Some(Display);
        self.units_menu_open = confirmed == Some(Units);
        self.grid_menu_open = confirmed == Some(Grid);
        state.transient = match confirmed {
            Some(Tags | Display | Units | Grid) => None,
            _ => active,
        };
        ui.data_mut(|d| d.insert_temp(id, state));
    }

    fn show_viewport_menu(
        &mut self,
        ui: &egui::Ui,
        menu: ViewportMenu,
        popup: egui::Popup<'_>,
    ) -> Option<egui::InnerResponse<()>> {
        use ViewportMenu::*;
        let (preferred_width, height_fraction, contents): (
            f32,
            f32,
            fn(&mut Self, &mut egui::Ui, f32),
        ) = match menu {
            Fit => {
                return popup.show(|ui| self.fit_view_menu_contents(ui));
            }
            Snap => return popup.show(|ui| self.snapping_menu_contents(ui)),
            Paint => return popup.show(|ui| self.paint_menu_contents(ui)),
            Tags => (400., 0.66, Self::tags_contents),
            Units => (440., 1., Self::units_menu_contents),
            Grid => (360., 1., |app, ui, _| app.grid_menu_contents(ui)),
            Display => (360., 0.66, Self::display_menu_contents),
        };
        let screen = ui.ctx().content_rect();
        let width = (screen.width() - 36.).clamp(1., preferred_width);
        let gap = 6.;
        let frame = crate::menu::frame(ui, 10);
        let available_height = screen.bottom() - popup.get_anchor_rect()?.bottom() - gap - 4.;
        let max_height = (available_height.min(screen.height() * height_fraction)
            - frame.total_margin().sum().y)
            .floor()
            .max(0.);
        popup
            .align(egui::RectAlign::BOTTOM_END)
            .gap(gap)
            .width(width + 20.)
            .frame(frame)
            .show(|ui| {
                ui.set_width(width);
                contents(self, ui, max_height);
            })
    }

    fn fit_view_menu_contents(&mut self, ui: &mut egui::Ui) {
        if ui
            .add(Self::menu_item_button(
                ui,
                tr!("app.center_view_on_axis_origin_0_0_0"),
                Some("origin"),
            ))
            .clicked()
        {
            self.fit_origin(ui.ctx());
            ui.close();
        }
        if ui
            .add_enabled(
                !self.selected.is_empty(),
                Self::menu_item_button(ui, tr!("app.fit_selection_to_view"), Some("fit_selection")),
            )
            .clicked()
        {
            self.fit_selection(ui.ctx());
            ui.close();
        }
        if ui
            .add(Self::menu_item_button(
                ui,
                tr!("app.fit_model_to_view"),
                Some("fit"),
            ))
            .clicked()
        {
            self.fit(ui.ctx());
            ui.close();
        }
    }

    fn units_menu_contents(&mut self, ui: &mut egui::Ui, max_height: f32) {
        let units = &mut self.doc.display.units;
        const SCROLL: &str = "viewport/units";
        let scroll = restored_scroll_area(
            ui,
            SCROLL,
            egui::ScrollArea::vertical()
                .id_salt(SCROLL)
                .max_height(max_height)
                .auto_shrink([false, true]),
        )
        .show(ui, |ui| Self::unit_settings_contents(ui, units, false));
        remember_scroll(ui.ctx(), SCROLL, scroll.state.clamped_offset());
    }

    fn grid_menu_contents(&mut self, ui: &mut egui::Ui) {
        let display = &mut self.doc.display;
        let unit = display.units.length;

        ui.control_checkbox(&mut display.grid, tr!("settings.show_grid"));
        ui.separator();

        grid_mode_control(
            ui,
            tr!("grid_menu.spacing"),
            &mut display.grid_auto_size,
            [tr!("grid_menu.automatic"), tr!("grid_menu.fixed")],
        );
        if display.grid_auto_size {
            ui.text_weak(tr!("grid_menu.spacing_follows_zoom"));
        } else {
            grid_length_control(
                ui,
                "settings/grid/spacing",
                tr!("settings.grid_spacing"),
                &mut display.grid_spacing,
                unit,
            )
            .on_hover_text(tr!("settings.spacing_controls_both_grid_lines_and_grid_snapping"));
        }
        ui.separator();

        grid_mode_control(
            ui,
            tr!("grid_menu.coverage"),
            &mut display.grid_infinite,
            [tr!("grid_menu.infinite"), tr!("grid_menu.fixed_size")],
        );
        if !display.grid_infinite {
            grid_length_control(
                ui,
                "settings/grid/max_length",
                tr!("grid_menu.side_length"),
                &mut display.grid_max_length,
                unit,
            )
            .on_hover_text(tr!("settings.length_of_each_side_of_the_square_centered"));
        }
        ui.control_checkbox(
            &mut display.grid_fade_beyond_model,
            tr!("settings.fade_grid_beyond_visible_model"),
        );
    }

    pub(in crate::app) fn unit_settings_contents(
        ui: &mut egui::Ui,
        units: &mut UnitSettings,
        framed: bool,
    ) {
        let colors = Palette::for_ui(ui);
        if framed {
            settings_ui::table_panel(ui, |ui| unit_settings_table(ui, units, true));
        } else {
            unit_settings_table(ui, units, false);
        }

        if framed {
            ui.add_space(22.);
            settings_ui::note(
                ui,
                tr!("sidebar.precision_controls_displayed_decimal_places_lengths_entered_without"),
            );
            return;
        }
        ui.add_space(4.);
        ui.text_label(
            RichText::new(tr!(
                "sidebar.precision_controls_displayed_decimal_places_lengths_entered_without"
            ))
            .small()
            .color(colors.muted),
        );
    }

    fn display_menu_contents(&mut self, ui: &mut egui::Ui, max_height: f32) {
        // egui starts the popup with its size from the preceding frame.
        // Measure this tab against the window's height limit instead.
        ui.set_max_height(max_height);
        ui.spacing_mut().item_spacing.y = 6.;
        let top = ui.cursor().top();
        crate::theme::segment_group(ui, |ui| {
            let count = DisplayMenuTab::ALL.len() as f32;
            let width = ((ui.available_width() - ui.spacing().item_spacing.x * (count - 1.))
                / count)
                .floor()
                .max(1.);
            for tab in DisplayMenuTab::ALL {
                if ui
                    .add_sized(
                        egui::vec2(width, 30.),
                        egui::Button::new(tab.label())
                            .selected(self.display_menu_tab == tab)
                            .wrap(),
                    )
                    .clicked()
                {
                    self.display_menu_tab = tab;
                }
            }
        });

        let mut before = self.doc.display.clone();
        let tab = self.display_menu_tab;
        let key = tab.scroll_key();
        let separator_height = 6.;
        let reset_height = ui.spacing().interact_size.y.max(
            ui.text_style_height(&egui::TextStyle::Button) + 2. * ui.spacing().button_padding.y,
        );
        let footer_height = separator_height + reset_height + 2. * ui.spacing().item_spacing.y;
        let body_height = (max_height - (ui.cursor().top() - top) - footer_height).max(0.);
        let scroll = restored_scroll_area(
            ui,
            key,
            egui::ScrollArea::vertical()
                .id_salt(key)
                .max_height(body_height)
                .min_scrolled_height(0.)
                .auto_shrink([false, true]),
        )
        .show(ui, |ui| match tab {
            DisplayMenuTab::Style => display_style(ui, &mut self.doc.display),
            DisplayMenuTab::Camera => self.display_camera(ui),
            DisplayMenuTab::Environment => display_environment(ui, &mut self.doc.display),
        });
        remember_scroll(ui.ctx(), key, scroll.state.clamped_offset());

        ui.add(egui::Separator::default().spacing(separator_height));
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), reset_height),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if ui
                    .add(
                        egui::Button::new(tr!("sidebar.reset_display"))
                            .min_size(egui::vec2(0., reset_height))
                            .truncate()
                            .frame_when_inactive(false),
                    )
                    .clicked()
                {
                    let display = &mut self.doc.display;
                    *display = DisplaySettings {
                        units: display.units,
                        tool_tooltips: display.tool_tooltips,
                        ..DisplaySettings::default()
                    };
                }
            },
        );

        before.grain_direction = self.doc.display.grain_direction;
        before.environment_horizon = self.doc.display.environment_horizon;
        before.ground_shadow = self.doc.display.ground_shadow;
        if before != self.doc.display {
            self.changed(ui.ctx());
        }
    }

    fn display_camera(&mut self, ui: &mut egui::Ui) {
        let before = self.doc.camera.clone();
        ui.text_label(RichText::new(tr!("view_controls.projection")).semibold());
        crate::theme::segment_group(ui, |ui| {
            let width = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.)
                .floor()
                .max(1.);
            for (projection, label) in [
                (Projection::Perspective, tr!("view_controls.perspective")),
                (Projection::Parallel, tr!("view_controls.parallel")),
            ] {
                let response = ui.add_sized(
                    [width, 30.],
                    egui::Button::new(label)
                        .selected(self.doc.camera.projection == projection)
                        .wrap(),
                );
                if response.clicked() {
                    self.doc.camera.projection = projection;
                }
                if projection == Projection::Parallel {
                    response.on_hover_text(tr!(
                        "view_controls.orthographic_projection_parallel_lines_stay_parallel"
                    ));
                }
            }
        });
        ui.add_enabled_ui(
            self.doc.camera.projection == Projection::Perspective,
            |ui| {
                let mut degrees = self.doc.camera.fov.to_degrees();
                if inspector_field(
                    ui,
                    "field_of_view",
                    tr!("view_controls.field_of_view"),
                    |ui| {
                        ui.control_slider(
                            egui::Slider::new(&mut degrees, 15. ..=100.)
                                .suffix(tr!("view_controls.degree_symbol")),
                        )
                    },
                )
                .changed()
                {
                    self.doc.camera.fov = degrees.to_radians();
                }
            },
        );
        ui.separator();
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
            if ui
                .add_sized(
                    [width, 30.],
                    egui::Button::new(tr!("view_controls.fit_model")).wrap(),
                )
                .clicked()
            {
                self.fit_viewport_bounds(self.viewport_model_bounds());
            }
            ui.add_enabled_ui(!self.selected.is_empty(), |ui| {
                if ui
                    .add_sized(
                        [width, 30.],
                        egui::Button::new(tr!("view_controls.fit_selection")).wrap(),
                    )
                    .clicked()
                {
                    self.fit_selection(ui.ctx());
                }
            });
        });
        if ui
            .add(egui::Button::new(tr!("view_controls.reset_camera")).frame_when_inactive(false))
            .clicked()
        {
            self.doc.camera = Camera::default();
            self.fit_viewport_bounds(self.viewport_model_bounds());
        }
        if before != self.doc.camera {
            self.camera_changed(ui.ctx());
        }
    }
}

fn grid_mode_control(ui: &mut egui::Ui, label: &str, value: &mut bool, choices: [&str; 2]) {
    ui.text_label(RichText::new(label).semibold());
    crate::theme::segment_group(ui, |ui| {
        let width = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.)
            .floor()
            .max(1.);
        for (choice, label) in [true, false].into_iter().zip(choices) {
            if ui
                .add_sized(
                    [width, 30.],
                    egui::Button::new(label).selected(*value == choice).wrap(),
                )
                .clicked()
            {
                *value = choice;
            }
        }
    });
}

fn grid_length_control(
    ui: &mut egui::Ui,
    key: &'static str,
    label: &str,
    meters: &mut f64,
    unit: LengthUnit,
) -> egui::Response {
    let mut value = *meters / unit.factor();
    let response = inspector_field(ui, key, label, |ui| {
        ui.add_sized(
            [ui.available_width(), 0.],
            egui::DragValue::new(&mut value)
                .range((0.000001 / unit.factor())..=(1e6 / unit.factor()))
                .speed(0.1)
                .suffix(format!(" {}", unit.symbol())),
        )
    });
    if response.changed() && value.is_finite() {
        *meters = (value * unit.factor()).clamp(0.000001, 1e6);
    }
    response
}

fn unit_settings_table(ui: &mut egui::Ui, units: &mut UnitSettings, wide: bool) {
    let width = ui.available_width();
    let labels = [
        tr!("units_menu.measurement"),
        tr!("finish_settings.unit"),
        tr!("units_menu.precision"),
    ];
    let mut compact = InspectorTable::new(
        width,
        [Column::flex(1.2), Column::flex(2.), Column::flex(1.)],
    )
    .striped()
    .cell_padding(4.);
    let mut expanded = InspectorTable::new(
        width,
        [
            Column::flex(1.3),
            Column::flex(2.),
            Column::flex(1.2),
            Column::flex(1.3),
        ],
    )
    .settings_rows(71.);
    if wide {
        expanded.header(
            ui,
            [labels[0], labels[1], labels[2], tr!("settings.example")],
        );
    } else {
        compact.header(ui, labels);
    }
    let mut row =
        |key: &str, label: &str, example: &str, edit: &mut dyn FnMut(usize, &mut egui::Ui)| {
            if wide {
                expanded.row(ui, key, |column, ui| match column {
                    0 => {
                        ui.text_strong(label);
                    }
                    3 => {
                        ui.text_label(
                            RichText::new(example)
                                .semibold()
                                .color(Palette::for_ui(ui).accent),
                        );
                    }
                    _ => edit(column, ui),
                });
            } else {
                compact.row(ui, key, |column, ui| {
                    if column == 0 {
                        unit_example(ui, label, example);
                    } else {
                        edit(column, ui)
                    }
                });
            }
        };
    let length_example = units.format_length(0.47625);
    row(
        "length",
        tr!("sidebar.length"),
        &length_example,
        &mut |column, ui| match column {
            1 => {
                unit_picker(
                    ui,
                    "length_unit",
                    tr!("sidebar.length"),
                    &mut units.length,
                    LengthUnit::ALL,
                    LengthUnit::label,
                );
                if matches!(units.length, LengthUnit::Inches | LengthUnit::Feet) {
                    ui.text_small(tr!("sidebar.length_format"));
                    unit_picker(
                        ui,
                        "length_format",
                        tr!("sidebar.length_format"),
                        &mut units.length_format,
                        LengthFormat::ALL,
                        LengthFormat::label,
                    );
                }
            }
            _ => {
                let label = tr!("sidebar.length_precision");
                if units.length_format == LengthFormat::Fractional
                    && matches!(units.length, LengthUnit::Inches | LengthUnit::Feet)
                {
                    let mut denominator = units.fraction_denominator();
                    if unit_picker(
                        ui,
                        "fraction_precision",
                        label,
                        &mut denominator,
                        &[1, 2, 4, 8, 16, 32, 64],
                        |denominator| {
                            if denominator == 1 {
                                "1 in".to_owned()
                            } else {
                                format!("1/{denominator} in")
                            }
                        },
                    ) {
                        units.fraction_denominator = denominator;
                    }
                } else {
                    decimal_precision(ui, label, &mut units.precision.length, 3);
                }
            }
        },
    );

    let area_example = units.format_area(0.57321);
    row(
        "area",
        tr!("sidebar.area"),
        &area_example,
        &mut |column, ui| match column {
            1 => {
                unit_picker(
                    ui,
                    "area_unit",
                    tr!("sidebar.area"),
                    &mut units.area,
                    AreaUnit::ALL,
                    AreaUnit::label,
                );
            }
            _ => decimal_precision(
                ui,
                tr!("sidebar.area_precision"),
                &mut units.precision.area,
                3,
            ),
        },
    );
    let volume_example = units.format_volume(0.023456);
    row(
        "volume",
        tr!("sidebar.volume"),
        &volume_example,
        &mut |column, ui| match column {
            1 => {
                unit_picker(
                    ui,
                    "volume_unit",
                    tr!("sidebar.volume"),
                    &mut units.volume,
                    VolumeUnit::ALL,
                    VolumeUnit::label,
                );
            }
            _ => decimal_precision(
                ui,
                tr!("sidebar.volume_precision"),
                &mut units.precision.volume,
                3,
            ),
        },
    );
    let angle_example = units.format_angle(37.56789);
    row(
        "angle",
        tr!("sidebar.angle"),
        &angle_example,
        &mut |column, ui| match column {
            1 => {
                unit_picker(
                    ui,
                    "angle_unit",
                    tr!("sidebar.angle"),
                    &mut units.angle,
                    AngleUnit::ALL,
                    AngleUnit::label,
                );
            }
            _ => decimal_precision(
                ui,
                tr!("sidebar.angle_precision"),
                &mut units.precision.angle,
                units.angle.default_precision(),
            ),
        },
    );
}

fn unit_example(ui: &mut egui::Ui, measurement: &str, example: &str) {
    ui.spacing_mut().item_spacing.y = 2.;
    ui.text_strong(measurement);
    ui.text_small(RichText::new(example).color(Palette::for_ui(ui).muted));
}

// Also report clicks on the current value so users can replace an automatic precision.
fn unit_picker<T: Copy + PartialEq, Text: Into<egui::WidgetText>>(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    value: &mut T,
    options: &[T],
    name: impl Fn(T) -> Text,
) -> bool {
    let picker = crate::theme::select_box(id)
        .selected_text(name(*value))
        .width(ui.available_width())
        .truncate()
        .show_ui(ui, |ui| {
            options.iter().copied().find(|&option| {
                ui.selectable_label(*value == option, name(option))
                    .clicked()
            })
        });
    picker.response.accessible_name(label);
    if let Some(option) = picker.inner.flatten() {
        *value = option;
        true
    } else {
        false
    }
}

fn decimal_precision(ui: &mut egui::Ui, label: &str, precision: &mut Option<u8>, default: u8) {
    let mut digits = precision.unwrap_or(default).min(MAX_DECIMAL_PLACES);
    let options: Vec<_> = (0..=MAX_DECIMAL_PLACES).collect();
    if unit_picker(
        ui,
        "decimal_precision",
        label,
        &mut digits,
        &options,
        |digits| format!("{:.*}", usize::from(digits), 0.),
    ) {
        *precision = Some(digits);
    }
}

fn display_section(
    ui: &mut egui::Ui,
    label: &str,
    key: &'static str,
    default_open: bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    ui.scope(|ui| {
        let open = restored_header_open(ui, key, default_open);
        let width = ui.available_width();
        ui.visuals_mut().collapsing_header_frame = true;
        let section = egui::CollapsingHeader::new(RichText::new(label).semibold())
            .id_salt(key)
            .default_open(default_open)
            .open(open)
            .show_unindented(ui, |ui| {
                ui.set_width(width);
                body(ui);
            });
        remember_section(ui.ctx(), section.header_response.id, key);
    });
}

fn display_style(ui: &mut egui::Ui, display: &mut DisplaySettings) {
    ui.text_label(RichText::new(tr!("sidebar.face_style")).semibold());
    let colors = Palette::for_ui(ui);
    let faces = FacePalette::for_ui(ui);
    egui::Frame::new()
        .stroke(Stroke::new(1., colors.border))
        .corner_radius(8)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                for style in FaceStyle::ALL {
                    let preview = egui::Atom::paint(egui::vec2(30., 26.), move |ui, args| {
                        face_style_preview(ui.painter(), args.rect, style, colors, faces);
                    });
                    if ui
                        .add(
                            egui::Button::selectable(
                                display.face_style == style,
                                (preview, style.label()),
                            )
                            .gap(8.)
                            .min_size(egui::vec2(0., 32.))
                            .wrap(),
                        )
                        .clicked()
                    {
                        display.face_style = style;
                    }
                }
            });
        });
    display_section(ui, tr!("sidebar.edge_style"), "edge_style", false, |ui| {
        let mut options = [
            (&mut display.edges, tr!("sidebar.edges")),
            (&mut display.back_edges, tr!("sidebar.back_edges")),
            (&mut display.profiles, tr!("sidebar.profiles")),
            (&mut display.depth_cue, tr!("sidebar.depth_cue")),
            (&mut display.endpoints, tr!("sidebar.endpoints")),
            (&mut display.extensions, tr!("sidebar.extensions")),
            (&mut display.smooth_curves, tr!("sidebar.smooth_curves")),
        ];
        let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]);
        for (index, row) in options.chunks_mut(2).enumerate() {
            table.row(ui, ("edge_options", index), |column, ui| {
                if let Some((value, label)) = row.get_mut(column) {
                    ui.control_checkbox(&mut **value, *label);
                }
            });
        }
        ui.add_enabled_ui(display.profiles, |ui| {
            inspector_field(ui, "profile_width", tr!("sidebar.profile_width"), |ui| {
                ui.control_slider(egui::Slider::new(&mut display.profile_width, 1. ..=8.))
            });
        });
    });
}

fn display_environment(ui: &mut egui::Ui, display: &mut DisplaySettings) {
    display_section(
        ui,
        tr!("environment.background"),
        "display_environment",
        true,
        |ui| {
            crate::environment::controls(ui, display);
        },
    );
    display_section(ui, tr!("sidebar.shadows"), "shadows", false, |ui| {
        ui.control_checkbox(&mut display.ground_shadow, tr!("sidebar.ground_shadow"));
        ui.control_checkbox(&mut display.shadows, tr!("sidebar.display_shadows"));
        ui.add_enabled_ui(display.shadows, |ui| {
            inspector_field(ui, "sun_direction", tr!("sidebar.direction"), |ui| {
                ui.control_slider(
                    egui::Slider::new(&mut display.sun_angle, 0. ..=360.)
                        .suffix(tr!("view_controls.degree_symbol")),
                )
            });
            inspector_field(ui, "sun_elevation", tr!("sidebar.elevation"), |ui| {
                ui.control_slider(
                    egui::Slider::new(&mut display.sun_elevation, 5. ..=85.)
                        .suffix(tr!("view_controls.degree_symbol")),
                )
            });
            inspector_field(ui, "shadow_darkness", tr!("sidebar.darkness"), |ui| {
                ui.control_slider(egui::Slider::new(&mut display.shadow_darkness, 0. ..=1.))
            });
        });
    });
    display_section(ui, tr!("sidebar.fog"), "fog", false, |ui| {
        ui.control_checkbox(&mut display.fog, tr!("sidebar.display_fog"));
        ui.add_enabled_ui(display.fog, |ui| {
            inspector_field(ui, "fog_start", tr!("sidebar.start"), |ui| {
                ui.add(
                    egui::DragValue::new(&mut display.fog_start)
                        .speed(0.5)
                        .range(0. ..=1e8)
                        .suffix(" m"),
                )
            });
            inspector_field(ui, "fog_end", tr!("sidebar.end"), |ui| {
                ui.add(
                    egui::DragValue::new(&mut display.fog_end)
                        .speed(0.5)
                        .range(0.1..=1e9)
                        .suffix(" m"),
                )
            });
            display.fog_end = display.fog_end.max(display.fog_start + 0.1);
        });
        inspector_field(ui, "fog_color", tr!("sidebar.background_fog_color"), |ui| {
            ui.spacing_mut().interact_size.x = ui.available_width();
            crate::environment::background_control(ui, display)
        });
    });
}

fn face_style_preview(
    painter: &egui::Painter,
    rect: Rect,
    style: FaceStyle,
    colors: Palette,
    faces: FacePalette,
) {
    let center = rect.center();
    let scale = rect.width().min(rect.height()) * 0.46;
    let point = |x, y| center + egui::vec2(x * scale, y * scale);
    let top = point(0., -1.);
    let left = point(-0.9, -0.55);
    let front = point(0., -0.1);
    let right = point(0.9, -0.55);
    let bottom_left = point(-0.9, 0.55);
    let bottom = point(0., 1.);
    let bottom_right = point(0.9, 0.55);
    let outline = Stroke::new(1.2, colors.ink);
    if style == FaceStyle::Wireframe {
        let back = point(0., 0.1);
        for end in [top, bottom_left, bottom_right] {
            painter.line_segment([back, end], Stroke::new(1., colors.muted));
        }
    } else {
        let fills = match style {
            FaceStyle::HiddenLine => [colors.paper; 3],
            FaceStyle::Monochrome => [faces.front, faces.side, faces.back],
            FaceStyle::Materials => faces.materials,
            FaceStyle::Shaded => [faces.front, faces.side, faces.shaded_side],
            FaceStyle::Wireframe => unreachable!(),
        };
        for (points, fill) in [
            ([top, right, front, left], fills[0]),
            ([left, front, bottom, bottom_left], fills[1]),
            ([front, right, bottom_right, bottom], fills[2]),
        ] {
            painter.add(egui::Shape::convex_polygon(
                points.to_vec(),
                fill,
                Stroke::NONE,
            ));
        }
    }
    painter.add(egui::Shape::closed_line(
        vec![top, right, bottom_right, bottom, bottom_left, left],
        outline,
    ));
    for end in [left, right, bottom] {
        painter.line_segment([front, end], outline);
    }
}

impl BenchUpApp {
    fn paint_menu_contents(&mut self, ui: &mut egui::Ui) {
        ui.set_width(256.);
        let padding = ui.spacing().button_padding.x as i8;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(padding, 6))
            .show(ui, |ui| {
                ui.text_label(tr!("view_controls.paint_by"));
                crate::theme::segment_group(ui, |ui| {
                    let button_width =
                        (ui.available_width() - ui.spacing().item_spacing.x).max(0.) / 2.;
                    for (target, label) in [
                        (PaintTarget::Face, tr!("view_controls.face")),
                        (PaintTarget::Group, tr!("view_controls.group")),
                    ] {
                        if ui
                            .add_sized(
                                [button_width, ui.spacing().interact_size.y],
                                egui::Button::new(label)
                                    .selected(self.paint_target == target)
                                    .wrap(),
                            )
                            .clicked()
                        {
                            self.paint_target = target;
                            self.set_tool(Tool::Paint);
                        }
                    }
                });
                ui.add_space(4.);
                ui.separator();
                ui.add_space(4.);
                self.paint_color_controls(ui);
                if !self.selected.is_empty()
                    && self.tool != Tool::Image
                    && self.selected_reference_image().is_none()
                {
                    self.clear_selection_color_button(ui);
                }
            });
    }

    fn paint_color_controls(&mut self, ui: &mut egui::Ui) {
        crate::inspector_table::inspector_field(ui, "paint_color", tr!("view_controls.choose_color"), |ui| {
            ui.spacing_mut().interact_size.x = ui.available_width();
            let response = ui.color_edit_button_srgb(&mut self.paint_color);
            if response.changed() {
                self.set_tool(Tool::Paint);
            }
            response
        });
        ui.add_space(6.);
        ui.text_label(
            RichText::new(tr!("view_controls.preset_colors"))
                .small()
                .color(Palette::for_ui(ui).muted),
        );
        let presets = [
            // Light hues, from warm to cool.
            [245, 182, 186],
            [250, 205, 160],
            [249, 235, 162],
            [186, 216, 172],
            [175, 204, 238],
            [217, 188, 231],
            // Saturated hues in the same order.
            [210, 48, 48],
            [239, 128, 45],
            [245, 210, 65],
            [60, 153, 88],
            [55, 105, 195],
            [133, 72, 181],
            // Muted hues in the same order.
            [195, 96, 67],
            [194, 132, 75],
            [225, 179, 87],
            [108, 148, 102],
            [95, 143, 177],
            [163, 121, 167],
            // Neutrals and wood tones, from light to dark.
            [255, 255, 255],
            [236, 231, 215],
            [201, 204, 207],
            [139, 145, 151],
            [148, 101, 65],
            [78, 84, 81],
        ];
        use crate::inspector_table::{Column, InspectorTable};
        let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 6]);
        for (row_index, row) in presets.chunks(6).enumerate() {
            if row_index > 0 {
                ui.add_space(4.);
            }
            table.row(ui, ("paint_preset_row", row_index), |column, cell| {
                let color = row[column];
                let rgb = Color32::from_rgb(color[0], color[1], color[2]);
                // Let narrow cells size the swatch instead of the default button minimum.
                cell.spacing_mut().interact_size.x = cell.available_width();
                cell.spacing_mut().button_padding.x = 0.;
                if cell
                    .add(egui::Button::new("").fill(rgb))
                    .on_hover_text(format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]))
                    .clicked()
                {
                    self.paint_color = color;
                    self.set_tool(Tool::Paint);
                }
            });
        }
    }

    fn clear_selection_color_button(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.);
        if ui
            .add_enabled(
                !self.doc.model.selection_locked(&self.selected),
                egui::Button::new(tr!("app.clear_color")).min_size(egui::vec2(
                    ui.available_width(),
                    ui.spacing().interact_size.y,
                )),
            )
            .on_hover_text(tr!("app.remove_color_from_the_selected_items_and_all"))
            .clicked()
        {
            let before = self.doc.model.clone();
            match self.doc.model.clear_colors(&self.selected) {
                Ok(()) => self.finish_edit(tr!("app.clear_color_2"), before, ui.ctx()),
                Err(message) => self.say(ui.ctx(), message),
            }
        }
    }

    pub(in crate::app) fn sections_menu(&mut self, ui: &mut egui::Ui) {
        let button = egui::Button::new((Self::menu_item_icon(ui, Some("sections")), tr!("view_controls.sections")))
            .gap(ui.spacing().icon_spacing)
            .right_text(crate::menu::submenu_arrow());
        let response = egui::menu::SubMenuButton::from_button(button)
            .ui(ui, |ui| {
                ui.set_width(208.);
                self.section_controls(ui);
            })
            .0
            .on_hover_text(tr!("view_controls.configure_section_planes_cuts_fill_and_axis_positions"));
        response.menu_press_target();
    }

    pub(in crate::app) fn section_controls(&mut self, ui: &mut egui::Ui) {
        let before = self.doc.display.clone();
        let d = &mut self.doc.display;
        Self::menu_checkbox(ui, &mut d.section_cuts, tr!("view_controls.section_cuts"));
        Self::menu_checkbox(ui, &mut d.section_fill, tr!("view_controls.section_fill"));
        ui.separator();
        let padding = ui.spacing().button_padding.x as i8;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(padding, 0))
            .show(ui, |ui| {
                let mut table = InspectorTable::new(
                    ui.available_width(),
                    [Column::fixed(112.), Column::flex(1.)],
                );
                for (axis, label) in [tr!("view_controls.x_vertical"), tr!("view_controls.y_vertical"), tr!("view_controls.z_horizontal")]
                    .into_iter()
                    .enumerate()
                {
                    table.row(ui, ("section_axis", axis), |column, cell| {
                        if column == 0 {
                            let response = cell
                                .control_checkbox(&mut d.section_axes[axis], label)
                                .on_hover_text(
                                    tr!("view_controls.keeps_geometry_on_the_negative_side_of_this"),
                                );
                            let released = response.menu_press_target() == Some(MenuPress::Released);
                            if released && !response.changed() {
                                d.section_axes[axis] = !d.section_axes[axis];
                            }
                            if released || response.changed() {
                                d.section_planes =
                                    d.section_axes.iter().any(|&enabled| enabled);
                            }
                        } else {
                            let offset = if axis == 2 {
                                &mut d.section_height
                            } else {
                                &mut d.section_offsets[axis]
                            };
                            cell.add(
                                egui::DragValue::new(offset)
                                    .speed(0.05)
                                    .range(-1e8..=1e8)
                                    .suffix(" m"),
                            );
                        }
                    });
                }
            });
        if self.doc.display != before {
            self.changed(ui.ctx());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_suffix(shape: &egui::Shape, suffix: &str) -> bool {
        match shape {
            egui::Shape::Text(text) => text.galley.job.text.ends_with(suffix),
            egui::Shape::Vec(shapes) => shapes.iter().any(|shape| has_suffix(shape, suffix)),
            _ => false,
        }
    }

    #[test]
    fn grid_length_field_converts_project_units_on_display_and_input() {
        fn frame(
            ctx: &egui::Context,
            time: &mut f64,
            length: &mut f64,
            unit: LengthUnit,
            events: Vec<egui::Event>,
        ) -> (Rect, egui::FullOutput) {
            *time += 0.02;
            let mut rect = Rect::NOTHING;
            let output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 300.))),
                    time: Some(*time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    rect =
                        grid_length_control(ui, "test_grid_length", "Maximum length", length, unit)
                            .rect;
                },
            );
            (rect, output)
        }
        for unit in [
            LengthUnit::Meters,
            LengthUnit::Feet,
            LengthUnit::Inches,
            LengthUnit::Millimeters,
        ] {
            let ctx = egui::Context::default();
            let mut time = 0.;
            let mut length = 3.048;
            let (rect, output) = frame(&ctx, &mut time, &mut length, unit, vec![]);
            let suffix = format!(" {}", unit.symbol());
            assert!(output
                .shapes
                .iter()
                .any(|shape| has_suffix(&shape.shape, &suffix)));
            assert_eq!(
                length, 3.048,
                "Changing display units changed the physical length"
            );
            let pos = rect.center();
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut time,
                    &mut length,
                    unit,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            let command = egui::Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            };
            frame(
                &ctx,
                &mut time,
                &mut length,
                unit,
                vec![
                    egui::Event::ModifiersChanged(command),
                    egui::Event::Key {
                        key: Key::A,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: command,
                    },
                    egui::Event::Text("12".into()),
                ],
            );
            frame(
                &ctx,
                &mut time,
                &mut length,
                unit,
                vec![egui::Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert!(
                (length - 12. * unit.factor()).abs() < 1e-9,
                "Input did not convert {:?}: {length}",
                unit
            );
            let physical_length = length;
            for changed_unit in [
                LengthUnit::Meters,
                LengthUnit::Feet,
                LengthUnit::Millimeters,
            ] {
                frame(&ctx, &mut time, &mut length, changed_unit, vec![]);
                assert_eq!(length, physical_length);
            }
        }
    }
}
