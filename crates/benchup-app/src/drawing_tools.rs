//! The annotation method belongs to preferences, the annotations to the sheet.
use super::*;

impl Preferences {
    // Older settings saved Navigate as the active tool, with the actual
    // annotation method in a separate field.
    pub(in crate::app) fn restore_method(&mut self) {
        if self.drawing_tool == DrawingTool::Pan {
            self.drawing_tool = match self.last_annotation {
                DrawingTool::Pan => DrawingTool::Edge,
                method => method,
            };
        }
        self.last_annotation = DrawingTool::Edge;
    }

    pub(super) fn effective_tool(&self, page: Option<&page::Page>) -> DrawingTool {
        if page.is_some_and(|p| p.supports(self.drawing_tool)) {
            self.drawing_tool
        } else {
            DrawingTool::Select
        }
    }
}

impl layout::Editor {
    pub(super) fn reconnect(
        &mut self,
        prefs: &mut Preferences,
        index: usize,
        note: &benchup_core::document::DrawingAnnotation,
    ) {
        prefs.drawing_tool = note.kind;
        self.activate(prefs.current, note.kind);
        self.cancel();
        self.repair = Some((index, note.tolerance));
    }
}

// Small vector glyphs stay legible at both toolbar sizes.
fn glyph(p: &egui::Painter, rect: Rect, tool: DrawingTool, color: Color32) {
    use DrawingTool::*;
    let c = rect.center();
    let stroke = Stroke::new(1.55, color);
    let pt = |x, y| c + egui::vec2(x, y);
    let line = |a, b| {
        p.line_segment([a, b], stroke);
    };
    let dot = |a| {
        p.circle_filled(a, 2., color);
    };
    match tool {
        Select => icons::rail_tool(
            p,
            Rect::from_center_size(c, Vec2::splat(30.)),
            Tool::Select,
            color,
        ),
        Edge => {
            line(pt(-7., 6.), pt(7., -6.));
            dot(pt(-7., 6.));
            dot(pt(7., -6.));
        }
        Horizontal | Vertical | Aligned | Baseline | BaselineVertical => {
            let x = match tool {
                Vertical | BaselineVertical => -Vec2::Y,
                Aligned => Vec2::angled(-0.65),
                _ => Vec2::X,
            };
            let y = egui::vec2(-x.y, x.x);
            let at = |a: f32, b: f32| c + x * a + y * b;
            let baseline = matches!(tool, Baseline | BaselineVertical);
            for a in [-8., 8.] {
                line(at(a, -7.), at(a, 7.));
            }
            let dim = |b: f32, end: f32| {
                line(at(-9., b), at(end + 1., b));
                for a in [-8., end] {
                    line(at(a - 1.7, b + 2.), at(a + 1.7, b - 2.));
                }
            };
            if baseline {
                dim(-4., 8.);
                dim(3., 1.);
                line(at(1., 1.), at(1., 8.));
            } else {
                dim(0., 8.);
            }
        }
        Distance => {
            line(pt(-8., -9.), pt(-8., 9.));
            p.circle_stroke(pt(5., 0.), 5., stroke);
            dot(pt(5., 0.));
            line(pt(-8., 0.), pt(5., 0.));
            line(pt(-8., 0.), pt(-5., -3.));
            line(pt(-8., 0.), pt(-5., 3.));
        }
        Angle => {
            let origin = pt(-8., 7.);
            line(origin, pt(9., 7.));
            line(origin, pt(3., -9.));
            p.add(egui::Shape::line(
                (0..=12)
                    .map(|i| origin + Vec2::angled(-0.97 * i as f32 / 12.) * 10.)
                    .collect(),
                stroke,
            ));
        }
        Radius | Diameter | Center => {
            p.circle_stroke(c, 7.5, stroke);
            if tool == Center {
                for d in [Vec2::X, Vec2::Y] {
                    line(c - d * 10., c + d * 10.);
                }
            } else {
                let d = egui::vec2(8., -8.);
                if tool == Diameter {
                    line(c - d, c + d);
                } else {
                    dot(c);
                    line(c, c + d);
                }
            }
        }
        Leader => {
            let a = pt(-8., 7.);
            dot(a);
            line(a, pt(-1., -4.));
            line(pt(-1., -4.), pt(9., -4.));
            line(pt(1., 0.), pt(7., 0.));
        }
        PartIndicator => icons::sized_line_icon(p, c, "part_indicator", color, 26.),
        Pan => {}
    }
}

impl State {
    pub(super) fn annotation_options(
        &mut self,
        ui: &egui::Ui,
        viewport: Rect,
        sheet: &mut DrawingSheet,
        hints: bool,
    ) {
        if viewport.height() < 80. {
            return;
        }
        let colors = ControlPalette::for_ui(ui);
        let enabled = ui.is_enabled();
        let tool = self.preferences.effective_tool(self.preview.as_deref());
        self.editor.activate(self.preferences.current, tool);
        let tools = if sheet.exploded {
            &[
                DrawingTool::Select,
                DrawingTool::PartIndicator,
                DrawingTool::Edge,
                DrawingTool::Angle,
            ][..]
        } else {
            &layout::TOOLS[..]
        };
        let width = (viewport.width() - 46.).max(80.);
        let divider_before = |method: DrawingTool| {
            method == DrawingTool::Edge
                || (!sheet.exploded
                    && matches!(
                        method,
                        DrawingTool::Baseline | DrawingTool::Angle | DrawingTool::Center
                    ))
        };
        let dividers = tools
            .iter()
            .filter(|&&method| divider_before(method))
            .count() as f32;
        let rail_width =
            |button_width: f32| tools.len() as f32 * (button_width + 2.) - 2. + dividers * 9.;
        let button_width = ((width - rail_width(0.)) / tools.len() as f32)
            .floor()
            .min(64.);
        let compact = viewport.height() < 275. || button_width < 60.;
        let size = if compact {
            Vec2::splat(36.)
        } else {
            egui::vec2(button_width, 54.)
        };
        let content = rail_width(size.x);
        let space = width;
        let rail = egui::Area::new(egui::Id::unique("drawings/annotation_options"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(viewport.center_bottom() - Vec2::Y * 16.)
            .constrain_to(viewport)
            .default_size(egui::vec2(width, size.y + 14.))
            .movable(false)
            .fade_in(false)
            .show(ui.ctx(), |ui| {
                if !enabled {
                    ui.disable();
                }
                tool_rail::rail_frame(ui, &colors)
                    .show(ui, |ui| {
                        workshop_controls::controls(ui);
                        ui.set_max_width(width);
                        ui.spacing_mut().item_spacing = egui::vec2(2., 0.);
                        ui.horizontal(|ui| {
                            let mut buttons = |ui: &mut egui::Ui| {
                                self.annotation_buttons(
                                    ui,
                                    tools,
                                    tool,
                                    size,
                                    compact,
                                    divider_before,
                                );
                            };
                            if content > space {
                                let key = "drawings/annotation_rail";
                                ui.style_mut().always_scroll_the_only_direction = true;
                                let scroll = sidebar::restored_scroll_area(
                                    ui,
                                    key,
                                    egui::ScrollArea::horizontal().max_width(space),
                                )
                                .show(ui, buttons);
                                sidebar::remember_scroll(
                                    ui.ctx(),
                                    key,
                                    scroll.state.clamped_offset(),
                                );
                            } else {
                                buttons(ui);
                            }
                        });
                    })
                    .response
                    .rect
            })
            .inner;
        if hints || sheet.exploded {
            let msg = self.editor.hint();
            let text = if compact {
                format!("{} · {msg}", layout::tool_label(tool))
            } else {
                msg.to_owned()
            };
            let galley = ui.painter().layout(
                text,
                FontId::proportional(text_size::SECONDARY),
                colors.ink,
                (viewport.width() - 54.).max(60.),
            );
            let rect = Rect::from_center_size(
                rail.center_top() - Vec2::Y * (12. + galley.size().y * 0.5),
                galley.size() + egui::vec2(20., 8.),
            );
            if rect.top() > viewport.top() {
                ui.painter().rect(
                    rect,
                    8,
                    colors.surface,
                    Stroke::new(1., colors.border),
                    egui::StrokeKind::Inside,
                );
                ui.painter()
                    .galley(rect.min + egui::vec2(10., 4.), galley, colors.ink);
            }
        }
    }

    fn annotation_buttons(
        &mut self,
        ui: &mut egui::Ui,
        tools: &[DrawingTool],
        tool: DrawingTool,
        size: Vec2,
        compact: bool,
        divider_before: impl Fn(DrawingTool) -> bool,
    ) {
        let colors = ControlPalette::for_ui(ui);
        ui.horizontal(|ui| {
            for &method in tools {
                if divider_before(method) {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(7., size.y), Sense::hover());
                    ui.painter().vline(
                        r.center().x,
                        r.top() + 6. ..=r.bottom() - 6.,
                        Stroke::new(1., colors.border),
                    );
                }
                let label = layout::tool_label(method);
                let available = method == DrawingTool::Select
                    || self
                        .preview
                        .as_ref()
                        .is_some_and(|page| page.supports(method));
                let response = ui.add_enabled(available, |ui: &mut egui::Ui| {
                    ui.allocate_exact_size(size, Sense::click()).1
                });
                let rect = response.rect;
                let active = tool == method;
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::RadioButton,
                        response.enabled(),
                        active,
                        label,
                    )
                });
                let hover = response.hovered() || response.has_focus();
                if active || hover {
                    ui.painter().rect_filled(
                        rect,
                        9,
                        if active {
                            colors.selected
                        } else {
                            colors.hover
                        },
                    );
                }
                if response.has_focus() {
                    colors.paint_focus_at(ui.painter(), rect, 9);
                }
                let ink = if !available {
                    colors.muted.gamma_multiply(0.35)
                } else if active {
                    colors.focus
                } else if hover {
                    colors.ink
                } else {
                    colors.muted
                };
                if compact {
                    glyph(ui.painter(), rect, method, ink);
                } else {
                    tool_rail::paint_rail_button(ui, rect, label, ink, |p, r| {
                        glyph(p, r, method, ink)
                    });
                }
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_disabled_hover_text(label)
                    .on_hover_text(label)
                    .clicked()
                {
                    self.preferences.drawing_tool = method;
                    self.editor.activate(self.preferences.current, method);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_tools_require_targets_in_one_view_and_restore_the_preferred_tool() {
        use DrawingTool::*;
        let view = |id, orientation| DrawingBlock {
            id,
            frame: [0., 0., 0.45, 0.45],
            content: DrawingContent::View {
                orientation,
                scale: None,
                back_edges: None,
                dimensions: Default::default(),
            },
        };
        let build = |doc: &Document, blocks: Vec<DrawingBlock>| {
            let scene = Scene::new(doc.name.clone(), doc.display.clone(), doc.model.clone());
            let mut set = DrawingSet::default();
            set.sheets[0].blocks = Some(blocks);
            let mut cache = None;
            page::Source::update(&mut cache, &scene, &set, 0, Default::default(), 1, true).unwrap();
            page::Page::build(
                cache.as_mut().unwrap(),
                &scene,
                &set,
                0,
                &settings(&set.sheets[0], &Preferences::default()),
                true,
            )
        };
        let mut doc = Document::default();
        doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let blank = build(&doc, vec![]);
        for tool in layout::TOOLS {
            assert_eq!(blank.supports(tool), tool == Select);
        }
        let single = build(&doc, vec![view(1, 2), view(2, 2)]);
        for tool in layout::TOOLS {
            assert_eq!(
                single.supports(tool),
                matches!(
                    tool,
                    Select | Edge | Horizontal | Baseline | Aligned | Center | Leader
                ),
                "{tool:?}"
            );
        }
        doc.model.add_edge(DVec3::Z, DVec3::Z + DVec3::X).unwrap();
        let parallel = build(&doc, vec![view(1, 2)]);
        assert!(parallel.supports(Distance));
        assert!(!parallel.supports(Angle));
        let bird =
            project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
        let top = build(&bird, vec![view(1, 1)]);
        let both = build(&bird, vec![view(1, 1), view(2, 2)]);
        let prefs = Preferences {
            drawing_tool: Radius,
            ..Default::default()
        };
        assert_eq!(prefs.effective_tool(Some(&top)), Select);
        assert_eq!(prefs.effective_tool(Some(&both)), Radius);
        for tool in layout::TOOLS {
            assert!(both.supports(tool), "{tool:?}");
        }
    }
}
