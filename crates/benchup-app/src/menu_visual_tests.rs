//! Offscreen captures of every menu type, for visual review in both themes.
//! Set `BENCHUP_MENU_QA_DIR` to choose the output folder, and
//! `BENCHUP_MENU_QA_SCENE` to render only the scenes whose name contains it.
//! `BENCHUP_MENU_QA_THEME=workshop` renders them in that color theme.
use super::*;

const SCALE: f32 = 2.;

struct Gallery {
    state: eframe::egui_wgpu::RenderState,
    dir: std::path::PathBuf,
}

impl Gallery {
    fn new() -> Self {
        let dir = std::env::var_os("BENCHUP_MENU_QA_DIR").map_or_else(
            || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qa/menus"),
            Into::into,
        );
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            state: gpu_test_state(),
            dir,
        }
    }

    fn open(&self, dark: bool, language: &str, size: Vec2) -> Harness {
        benchup_core::i18n::set_language(language);
        let mut h = Harness::with_textures(Some(Default::default()));
        h.ctx.set_os(egui::os::OperatingSystem::Mac);
        h.ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        h.ctx.set_pixels_per_point(SCALE);
        let mut cc = eframe::CreationContext::_new_kittest(h.ctx.clone());
        cc.wgpu_render_state = Some(self.state.clone());
        assert!(renderer::install(&cc));
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/side-table.bup"))
                .unwrap();
        h.app = BenchUpApp::with_document(doc, None, true);
        h.app.general_settings.language = language.into();
        let theme = ColorTheme::from(std::env::var("BENCHUP_MENU_QA_THEME").unwrap_or_default());
        h.app.general_settings.light_theme = theme;
        h.app.general_settings.dark_theme = theme;
        h.size = size;
        for _ in 0..4 {
            h.frame(vec![], egui::Modifiers::NONE);
        }
        h.app.fit(&h.ctx);
        h.time += 1.;
        h.frame(vec![], egui::Modifiers::NONE);
        h
    }

    fn save(&self, h: &mut Harness, name: &str) {
        use eframe::wgpu;
        let state = &self.state;
        let (device, queue) = (&state.device, &state.queue);
        let [width, height] = [h.size.x, h.size.y].map(|v| (v * SCALE) as u32);
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = |format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Menu capture"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let color = texture(
            state.target_format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let depth = texture(
            wgpu::TextureFormat::Depth32Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let [view, depth_view] =
            [&color, &depth].map(|texture| texture.create_view(&Default::default()));
        for _ in 0..3 {
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let jobs = h.ctx.tessellate(output.shapes, output.pixels_per_point);
            let screen = eframe::egui_wgpu::ScreenDescriptor {
                size_in_pixels: [width, height],
                pixels_per_point: output.pixels_per_point,
            };
            let mut textures = std::mem::take(h.textures.as_mut().unwrap());
            let mut renderer = state.renderer.write();
            for (id, deltas) in &textures.set {
                for delta in deltas {
                    renderer.update_texture(device, queue, *id, delta);
                }
            }
            textures.clear();
            let mut encoder = device.create_command_encoder(&Default::default());
            let buffers = renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Menu capture"),
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            renderer.render(&mut pass.forget_lifetime(), &jobs, &screen);
            queue.submit(buffers.into_iter().chain([encoder.finish()]));
        }
        let stride = (width * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Menu readback"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            extent,
        );
        queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.unwrap());
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        let rgba: Vec<u8> = mapped
            .chunks(stride as usize)
            .flat_map(|row| row[..width as usize * 4].iter().copied())
            .collect();
        let file = std::fs::File::create(self.dir.join(format!("{name}.png"))).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&rgba)
            .unwrap();
    }
}

fn hover(h: &mut Harness, pos: Pos2) -> egui::FullOutput {
    h.frame(vec![egui::Event::PointerMoved(pos)], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE);
    h.frame(vec![], egui::Modifiers::NONE)
}

fn main_menu(h: &mut Harness, path: &[&str]) {
    let (section, path) = path.split_first().unwrap();
    h.open_main_menu_section(section);
    let mut output = h.frame(vec![], egui::Modifiers::NONE);
    for label in path {
        let pos = menu_text_position(&output, label);
        output = hover(h, pos);
    }
}

fn first_part(h: &mut Harness) -> (u64, String) {
    let object = h
        .app
        .doc
        .model
        .objects
        .values()
        .find(|o| !o.name.is_empty())
        .unwrap();
    (object.id, object.name.clone())
}

fn right_click(h: &mut Harness, pos: Pos2) -> egui::FullOutput {
    let output = open_context_menu(h, pos);
    drop(output);
    h.frame(vec![], egui::Modifiers::NONE)
}

fn dropdown(h: &mut Harness, label: &str) -> egui::FullOutput {
    let pos = accessible_control_position(h, label);
    h.click(pos);
    h.frame(vec![], egui::Modifiers::NONE)
}

type Scene = (&'static str, &'static str, Vec2, fn(&mut Harness));

fn wood_catalog(h: &mut Harness) {
    h.app.open_material_settings(&h.ctx);
    let stock = &mut h.app.general_settings.stock;
    stock.initialize_wood_stock();
    for index in [9, 7, 4, 1] {
        stock.wood.remove(index);
    }
    h.app.general_settings.catalog.selected[0] = Some(stock.wood[4].id);
    h.frame(vec![], egui::Modifiers::NONE);
}

fn scenes() -> Vec<Scene> {
    const SIZE: Vec2 = egui::vec2(1440., 900.);
    vec![
        (
            "wood-catalog",
            "fr_FR",
            egui::vec2(1260., 836.),
            wood_catalog,
        ),
        (
            "wood-catalog-compact",
            "fr_FR",
            egui::vec2(900., 800.),
            wood_catalog,
        ),
        (
            "wood-catalog-confirm",
            "fr_FR",
            egui::vec2(1260., 836.),
            |h| {
                wood_catalog(h);
                let output = h.frame(vec![], egui::Modifiers::NONE);
                h.click(text_position(&output, tr!("stock_settings.default_wood")));
            },
        ),
        ("sketch-stock", "en_US", SIZE, |h| {
            h.app.general_settings.stock.wood = [
                "White oak", "Black walnut", "Birch plywood", "Hard maple", "Red cedar", "Pine", "Ash",
            ]
                .map(|name| stock_settings::Stock {
                    name: name.into(),
                    ..Default::default()
                })
                .to_vec();
            h.app.set_tool(Tool::Sketch);
            h.frame(vec![], egui::Modifiers::NONE);
            h.time += 1.;
            let output = h.frame(vec![], egui::Modifiers::NONE);
            h.click(text_position_in(&output, "Black walnut", h.app.viewport));
        }),
        ("app-menu-file", "en_US", SIZE, |h| {
            main_menu(h, &[tr!("app.file"), tr!("app.import")])
        }),
        ("app-menu-edit", "en_US", SIZE, |h| {
            let (id, _) = first_part(h);
            h.app.selected = [id].into();
            main_menu(h, &[tr!("app.edit")]);
        }),
        ("app-menu-view", "en_US", SIZE, |h| {
            main_menu(h, &[tr!("app.view"), tr!("view_controls.sections")])
        }),
        ("app-menu-keyboard", "en_US", SIZE, |h| {
            h.open_main_menu();
            for key in [
                Key::ArrowDown,
                Key::ArrowRight,
                Key::ArrowDown,
                Key::ArrowDown,
            ] {
                h.key(key);
                h.frame(vec![], egui::Modifiers::NONE);
            }
        }),
        ("app-menu-help", "en_US", SIZE, |h| {
            main_menu(h, &[tr!("app.help")])
        }),
        ("app-menu-edit-fr", "fr_FR", SIZE, |h| {
            let (id, _) = first_part(h);
            h.app.selected = [id].into();
            main_menu(h, &[tr!("app.edit")]);
        }),
        ("app-menu-file-vi", "vi_VN", SIZE, |h| {
            main_menu(h, &[tr!("app.file"), tr!("app.import")])
        }),
        ("app-menu-file-zh", "zh_CN", SIZE, |h| {
            main_menu(h, &[tr!("app.file"), tr!("app.import")])
        }),
        ("context-viewport", "en_US", SIZE, |h| {
            let (id, _) = first_part(h);
            h.app.selected = [id].into();
            let pos = h.app.viewport.center();
            right_click(h, pos);
            hover(h, pos + egui::vec2(60., 90.));
        }),
        ("context-parts-list", "en_US", SIZE, |h| {
            let (_, name) = first_part(h);
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let pos = text_position(&output, &name);
            right_click(h, pos);
        }),
        ("context-shaping-submenu", "en_US", SIZE, |h| {
            h.app
                .switch_main_section(MainSection::Shaping, &h.ctx.clone());
            h.time += 1.;
            let pos = h.app.viewport.center() + egui::vec2(250., 80.);
            let output = right_click(h, pos);
            let pos = menu_text_position(&output, tr!("shaping.routing"));
            hover(h, pos);
        }),
        ("dropdown-camera", "en_US", SIZE, |h| {
            dropdown(h, tr!("view_controls.camera"));
        }),
        ("dropdown-snapping", "en_US", SIZE, |h| {
            dropdown(h, tr!("app.snapping"));
        }),
        ("dropdown-paint", "en_US", SIZE, |h| {
            dropdown(h, tr!("view_controls.color"));
        }),
        ("dropdown-units", "en_US", SIZE, |h| {
            dropdown(h, tr!("sidebar.units"));
        }),
        ("dropdown-display", "en_US", SIZE, |h| {
            dropdown(h, tr!("sidebar.display"));
        }),
        ("tag-menu", "en_US", SIZE, |h| {
            for name in ["Frame", "Top"] {
                h.app.doc.model.add_tag(name).unwrap();
            }
            dropdown(h, tr!("sidebar.tags"));
            dropdown(h, &tr!("tag_menu.color", "Frame"));
        }),
        ("combo-parts-grouping", "en_US", SIZE, |h| {
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let pos = text_position(&output, tr!("design.shape"));
            h.click(pos);
        }),
        ("tool-strip-flyout", "en_US", SIZE, |h| {
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let pos = text_position(&output, tr!("tools.advanced"));
            hover(h, pos);
        }),
        ("tool-strip-context", "en_US", SIZE, |h| {
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let pos = text_position(&output, Tool::Orbit.label());
            right_click(h, pos);
        }),
        ("hint-line", "en_US", SIZE, |h| {
            h.app.set_tool(Tool::Line);
            h.click(h.app.viewport.center());
            h.frame(vec![], egui::Modifiers::NONE);
        }),
        ("hint-erase", "en_US", SIZE, |h| h.app.set_tool(Tool::Erase)),
        (
            "hint-select-fr-narrow",
            "fr_FR",
            egui::vec2(1000., 720.),
            |h| h.app.set_tool(Tool::Select),
        ),
        ("hint-extrude-zh", "zh_CN", SIZE, |h| {
            h.app.set_tool(Tool::PushPull)
        }),
        ("stage-joinery", "en_US", SIZE, |h| {
            h.app
                .switch_main_section(MainSection::Joinery, &h.ctx.clone());
            h.time += 1.;
        }),
        ("stage-cut-list", "en_US", SIZE, |h| {
            h.app
                .switch_main_section(MainSection::CutList, &h.ctx.clone())
        }),
        ("stage-narrow-fr", "fr_FR", egui::vec2(1000., 720.), |_| {}),
        ("start-import", "en_US", SIZE, |h| {
            h.app.project.modified = false;
            h.app.request_project(projects::Action::New, &h.ctx.clone());
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let pos = text_position(&output, tr!("app.import"));
            h.click(pos);
        }),
        ("icon-sheet", "en_US", egui::vec2(1240., 1000.), |h| {
            h.ctx.on_end_pass("icon_sheet", std::sync::Arc::new(|ui| paint_icon_sheet(ui.ctx())));
        }),
        ("selected-part-design", "en_US", SIZE, |h| select_part(h)),
        ("selected-part-cut-list", "en_US", SIZE, |h| {
            select_part(h);
            h.app
                .switch_main_section(MainSection::CutList, &h.ctx.clone());
            h.time += 1.;
        }),
        ("drawings-add", "en_US", SIZE, |h| {
            h.app
                .switch_main_section(MainSection::Drawings, &h.ctx.clone());
            h.time += 1.;
            let output = h.frame(vec![], egui::Modifiers::NONE);
            let pos = text_position(&output, tr!("drawings.add"));
            h.click(pos);
        }),
    ]
}

/// Every icon on one page, to compare their weight and style.
fn paint_icon_sheet(ctx: &egui::Context) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Debug,
        egui::Id::unique("icon_sheet"),
    ));
    let colors = ControlPalette::new(crate::color_theme::Appearance::of(ctx));
    let page = ctx.viewport_rect();
    painter.rect_filled(page, 0, colors.surface);
    let cell = egui::vec2(100., 74.);
    let mut index = 0;
    let mut place = |label: &str| {
        let columns = (page.width() / cell.x) as usize;
        let corner = page.min + egui::vec2((index % columns) as f32, (index / columns) as f32) * cell;
        index += 1;
        painter.text(
            corner + egui::vec2(cell.x / 2., 58.),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(8.),
            colors.muted,
        );
        corner + egui::vec2(cell.x / 2., 28.)
    };
    for tool in crate::icons::ALL_TOOLS {
        let center = place(&format!("{tool:?}"));
        let rect = Rect::from_center_size(center, Vec2::splat(36.));
        crate::icons::rail_tool(&painter, rect, tool, colors.ink);
    }
    for kind in crate::icons::LINE_ICONS {
        let center = place(kind);
        crate::icons::line_icon(&painter, center - egui::vec2(18., 0.), kind, colors.ink);
        crate::icons::menu_icon(&painter, center + egui::vec2(18., 0.), kind);
    }
}

/// Rows, tools and pieces that show the selection color of the theme.
fn select_part(h: &mut Harness) {
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let pos = text_position(&output, "Top");
    h.click(pos);
}

#[test]
#[ignore = "Requires a GPU adapter; writes menu captures to BENCHUP_MENU_QA_DIR or target/qa/menus"]
fn gpu_renders_menus_in_both_themes() {
    let gallery = Gallery::new();
    let only = std::env::var("BENCHUP_MENU_QA_SCENE").unwrap_or_default();
    let mut failed = Vec::new();
    for (name, language, size, open) in scenes() {
        if !name.contains(&only) {
            continue;
        }
        for (dark, theme) in [(false, "light"), (true, "dark")] {
            let name = format!("{name}-{theme}");
            // One missing label must not hide the rest of the gallery.
            let mut h = gallery.open(dark, language, size);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                open(&mut h);
                // Let popups finish fading in.
                h.frame(vec![], egui::Modifiers::NONE);
                h.time += 1.;
                gallery.save(&mut h, &name);
            }));
            if result.is_err() {
                h.textures.as_mut().unwrap().clear();
                failed.push(name);
            }
        }
    }
    benchup_core::i18n::set_language("en_US");
    assert!(
        failed.is_empty(),
        "Scenes that could not be captured: {failed:?}"
    );
}
