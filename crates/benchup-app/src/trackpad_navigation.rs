use super::*;
use egui::{Event, MouseWheelSource, MouseWheelUnit, TouchPhase};

#[derive(Clone, Copy)]
pub(in crate::app) enum TrackpadSwipe {
    Outside,
    Inside { orbit_pivot: Option<DVec3> },
}

impl BenchUpApp {
    fn trackpad_enabled(&self) -> bool {
        cfg!(any(target_os = "macos", test)) && self.general_settings.trackpad_gestures
    }

    pub(in crate::app) fn viewport_wheel_scroll(&self, ctx: &egui::Context) -> f32 {
        if !self.trackpad_enabled() {
            return ctx.input(|input| input.smooth_scroll_delta.y);
        }

        let options = ctx.options(|options| options.input_options);
        ctx.input(|input| {
            let is_trackpad = |source| {
                matches!(
                    source,
                    MouseWheelSource::Trackpad | MouseWheelSource::Momentum
                )
            };
            let has_trackpad = input.events.iter().any(|event| {
                matches!(*event, Event::MouseWheel { source, phase: TouchPhase::Move, delta, .. }
                    if is_trackpad(source) && delta != Vec2::ZERO)
            });
            if !has_trackpad && !input.scroll_source().is_some_and(is_trackpad) {
                return input.smooth_scroll_delta.y;
            }

            // egui sums all sources into one smoothed delta. For a mixed frame,
            // take just the physical wheel samples so a swipe never zooms too.
            input
                .events
                .iter()
                .filter_map(|event| match *event {
                    Event::MouseWheel {
                        source,
                        phase: TouchPhase::Move,
                        unit,
                        delta,
                        modifiers,
                    } if !is_trackpad(source) && !modifiers.matches_any(options.zoom_modifier) => {
                        let horizontal = modifiers.matches_any(options.horizontal_scroll_modifier);
                        let vertical = modifiers.matches_any(options.vertical_scroll_modifier);
                        let y = match (horizontal, vertical) {
                            (true, false) => 0.,
                            (false, true) => delta.x + delta.y,
                            _ => delta.y,
                        };
                        Some(
                            y * match unit {
                                MouseWheelUnit::Point => 1.,
                                MouseWheelUnit::Line => options.line_scroll_speed,
                                MouseWheelUnit::Page => input.viewport_rect().height(),
                            },
                        )
                    }
                    _ => None,
                })
                .sum()
        })
    }

    pub(in crate::app) fn trackpad_viewport_navigation(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
    ) {
        if !self.trackpad_enabled() || !ctx.input(|input| input.focused) {
            self.trackpad_swipe = None;
            return;
        }
        let events: Vec<_> = ctx.input(|input| {
            input
                .events
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        Event::MouseWheel {
                            source: MouseWheelSource::Trackpad,
                            ..
                        } | Event::Zoom(_)
                    )
                })
                .cloned()
                .collect()
        });
        if events.is_empty() {
            return;
        }

        let anchor = ctx.input(|input| input.pointer.hover_pos()).filter(|&pos| {
            response.hovered()
                && self.viewport_gestures_allowed(ctx, response)
                && ctx.memory(|memory| memory.top_modal_layer().is_none())
                && self.gesture.is_none()
                && self.section_drag.is_none()
                && !self.compass_contains(pos)
                && !self.section_handle_at(pos)
        });
        let mut changed = false;
        let mut pinch_scroll = 0.;
        for event in events {
            match event {
                Event::MouseWheel {
                    phase: TouchPhase::End | TouchPhase::Cancel,
                    ..
                } => {
                    self.trackpad_swipe = None;
                }
                Event::MouseWheel {
                    phase,
                    delta,
                    modifiers,
                    ..
                } => {
                    if phase == TouchPhase::Start {
                        self.trackpad_swipe = None;
                    }
                    if anchor.is_none() {
                        self.trackpad_swipe = Some(TrackpadSwipe::Outside);
                    }
                    if delta == Vec2::ZERO || !delta.is_finite() {
                        continue;
                    }
                    let mut orbit_pivot = match self.trackpad_swipe {
                        Some(TrackpadSwipe::Outside) => continue,
                        Some(TrackpadSwipe::Inside { orbit_pivot }) => orbit_pivot,
                        None => None,
                    };
                    self.interrupt_view_transition(ctx);
                    if modifiers.alt {
                        self.orbit_viewport(dv(delta), &mut orbit_pivot);
                    } else {
                        self.pan_viewport(dv(delta));
                        orbit_pivot = None;
                    }
                    self.trackpad_swipe = Some(TrackpadSwipe::Inside { orbit_pivot });
                    changed = true;
                }
                Event::Zoom(factor) if factor > 0. && factor.is_finite() => {
                    // The camera uses an exponential zoom curve, as for touch pinch.
                    pinch_scroll += f64::from(factor).ln() / 0.002;
                }
                _ => {}
            }
        }
        if let Some(anchor) = anchor
            && pinch_scroll.abs() > 1e-9
        {
            self.interrupt_view_transition(ctx);
            self.zoom_camera_at(pinch_scroll, anchor);
            changed = true;
        }
        if changed {
            self.camera_changed(ctx);
        }
    }
}
