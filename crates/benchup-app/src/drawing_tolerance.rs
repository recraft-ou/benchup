//! General fabrication tolerances belong to the drawing set. Individual
//! dimensions can override them independently of units and print scale.
use super::*;
use Tolerance::{Asymmetric, Limits, Off, Symmetric};
use benchup_core::{
    LengthFormat, LengthUnit, UnitSettings,
    document::{DrawingEdgeTolerance, DrawingTolerance as Tolerance},
};

fn deviations(tolerance: Tolerance) -> (f64, f64) {
    match tolerance {
        Off => (0., 0.),
        Symmetric(value) => (value, value),
        Asymmetric { upper, lower } | Limits { upper, lower } => (upper, lower),
    }
}

pub(super) fn rescale(tolerance: Tolerance, factor: f64) -> Tolerance {
    let (upper, lower) = deviations(tolerance);
    let (upper, lower) = (upper * factor, lower * factor);
    match tolerance {
        Off => Off,
        Symmetric(_) => Symmetric(upper),
        Asymmetric { .. } => Asymmetric { upper, lower },
        Limits { .. } => Limits { upper, lower },
    }
}

fn compose(
    nominal: f64,
    tolerance: Tolerance,
    value: impl Fn(f64) -> String,
    deviation: impl Fn(f64) -> String,
) -> String {
    match tolerance {
        Off => value(nominal),
        Symmetric(delta) => format!("{} ±{}", value(nominal), deviation(delta)),
        Asymmetric { upper, lower } => format!(
            "{} +{}/-{}",
            value(nominal),
            deviation(upper),
            deviation(lower)
        ),
        Limits { upper, lower } => {
            format!("{} - {}", value(nominal - lower), value(nominal + upper))
        }
    }
}

// Avoid printing a nonzero tolerance as zero when the sheet uses coarse
// precision. Bound repeating decimals introduced by unit conversions.
fn decimal(value: f64) -> String {
    if value == 0. {
        return "0".into();
    }
    let places = (5. - value.abs().log10().floor()).clamp(1., 12.) as usize;
    let text = format!("{value:.places$}");
    text.trim_end_matches('0').trim_end_matches('.').into()
}

fn decimal_label(
    nominal: f64,
    tolerance: Tolerance,
    factor: f64,
    symbol: &str,
    precision: u8,
) -> String {
    let tolerance = rescale(tolerance, 1. / factor);
    let (upper, lower) = deviations(tolerance);
    let decimals = |v| decimal(v).split_once('.').map_or(0, |(_, f)| f.len());
    let places = usize::from(precision.min(benchup_core::units::MAX_DECIMAL_PLACES))
        .max(decimals(upper))
        .max(decimals(lower));
    let degree = if symbol == "°" { "°" } else { "" };
    let mut label = compose(
        nominal / factor,
        tolerance,
        |v| format!("{v:.places$}{degree}"),
        |v| format!("{}{degree}", decimal(v)),
    );
    if degree.is_empty() {
        label.push(' ');
        label.push_str(symbol);
    }
    label
}

const INCH_STEP: f64 = 0.0254 / 64.;

fn fraction_denominator(upper: f64, lower: f64) -> Option<u8> {
    [1, 2, 4, 8, 16, 32, 64].into_iter().find(|denominator| {
        [upper, lower].into_iter().all(|d| {
            let ticks = d / LengthUnit::Inches.factor() * f64::from(*denominator);
            d == 0. || (ticks >= 0.5 && (ticks - ticks.round()).abs() < 1e-8)
        })
    })
}

fn inch_input(value: f64) -> String {
    if let Some(fraction_denominator) = fraction_denominator(value, 0.) {
        let inches = UnitSettings {
            length: LengthUnit::Inches,
            length_format: LengthFormat::Fractional,
            fraction_denominator,
            ..Default::default()
        };
        return inches.format_length(value).trim_end_matches(" in").into();
    }
    decimal(value / LengthUnit::Inches.factor())
}

pub(super) fn length(
    mut units: UnitSettings,
    nominal: f64,
    tolerance: Option<Tolerance>,
) -> String {
    let Some(tolerance) = tolerance else {
        return units.format_length(nominal);
    };
    if units.length_format == LengthFormat::Fractional
        && matches!(units.length, LengthUnit::Inches | LengthUnit::Feet)
    {
        let (upper, lower) = deviations(tolerance);
        if let Some(denominator) = fraction_denominator(upper, lower) {
            units.fraction_denominator = denominator.max(units.fraction_denominator());
            let inches = UnitSettings {
                length: LengthUnit::Inches,
                ..units
            };
            return compose(
                nominal,
                tolerance,
                |v| units.format_length(v),
                |d| inches.format_length(d),
            );
        }
        // A finer or non-binary deviation cannot be expressed in 64ths.
        units.length = LengthUnit::Inches;
    }
    decimal_label(
        nominal,
        tolerance,
        units.length.factor(),
        units.length.symbol(),
        units.precision.length.unwrap_or(3),
    )
}

pub(super) fn angle(units: UnitSettings, nominal: f64, tolerance: Option<Tolerance>) -> String {
    let Some(tolerance) = tolerance else {
        return units.format_angle(nominal);
    };
    decimal_label(
        nominal,
        tolerance,
        units.angle.factor(),
        units.angle.symbol(),
        units
            .precision
            .angle
            .unwrap_or_else(|| units.angle.default_precision()),
    )
}

fn input(ui: &mut egui::Ui, name: &str, value: &mut f64, units: UnitSettings, angular: bool) {
    let fractional = !angular
        && units.length_format == LengthFormat::Fractional
        && units.length == LengthUnit::Inches;
    let (factor, symbol, step) = if angular {
        (units.angle.factor(), units.angle.symbol(), 0.01)
    } else if fractional {
        (units.length.factor(), units.length.symbol(), INCH_STEP / 8.)
    } else {
        (units.length.factor(), units.length.symbol(), 0.00001)
    };
    crate::inspector_table::inspector_field(ui, name, name, |ui| {
        let response = ui
            .add_sized(
                [ui.available_width(), 24.],
                egui::DragValue::new(&mut *value)
                    .range(0.0..=f64::MAX)
                    .speed(step)
                    .max_decimals(12)
                    .suffix(if symbol == "°" {
                        symbol.to_owned()
                    } else {
                        format!(" {symbol}")
                    })
                    .update_while_editing(false)
                    .custom_formatter(|v, _| {
                        if fractional {
                            inch_input(v)
                        } else {
                            decimal(v / factor)
                        }
                    })
                    .custom_parser(|s| {
                        let result = if angular {
                            precision::angle(s, units.angle)
                        } else {
                            precision::length(s, units.length)
                        };
                        result.ok().filter(|v| v.is_finite() && *v >= 0.)
                    }),
            )
            .accessible_name(name);
        // Keep typed decimals and formulas exact, even on fractional sheets.
        if fractional && response.dragged() {
            *value = (*value / INCH_STEP).round() * INCH_STEP;
        }
        response
    });
}

fn choices(
    units: UnitSettings,
    angular: bool,
    seed: Option<Tolerance>,
) -> [(&'static str, Tolerance); 3] {
    let default = if angular {
        0.1
    } else if matches!(
        units.length,
        LengthUnit::Inches | LengthUnit::Feet | LengthUnit::Yards
    ) {
        INCH_STEP
    } else {
        0.0005
    };
    let (upper, lower) = deviations(seed.filter(|t| *t != Off).unwrap_or(Symmetric(default)));
    [
        (tr!("drawings.tolerance_symmetric"), Symmetric(upper)),
        (
            tr!("drawings.tolerance_asymmetric"),
            Asymmetric { upper, lower },
        ),
        (tr!("drawings.tolerance_limits"), Limits { upper, lower }),
    ]
}

fn fields(ui: &mut egui::Ui, selected: &mut Tolerance, mut units: UnitSettings, angular: bool) {
    if units.length_format == LengthFormat::Fractional && units.length == LengthUnit::Feet {
        units.length = LengthUnit::Inches;
    }
    match selected {
        Off => (),
        Symmetric(delta) => input(
            ui,
            tr!("drawings.tolerance_deviation"),
            delta,
            units,
            angular,
        ),
        Asymmetric { upper, lower } | Limits { upper, lower } => {
            input(ui, tr!("drawings.tolerance_upper"), upper, units, angular);
            input(ui, tr!("drawings.tolerance_lower"), lower, units, angular);
        }
    }
}

pub(super) fn sidebar(ui: &mut egui::Ui, general: &mut DrawingTolerances, units: UnitSettings) {
    for (key, title, selected, angular) in [
        (
            "drawings/length_tolerance",
            tr!("app.length"),
            &mut general.length,
            false,
        ),
        (
            "drawings/angle_tolerance",
            tr!("app.angle"),
            &mut general.angle,
            true,
        ),
    ] {
        ui.push_id(key, |ui| {
            let options = choices(units, angular, *selected);
            let label = options
                .iter()
                .find_map(|&(label, t)| (Some(t) == *selected).then_some(label))
                .unwrap_or(tr!("common.none"));
            crate::inspector_table::inspector_field(ui, key, title, |ui| {
                crate::theme::select_box(key)
                    .width(ui.available_width())
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(selected, None, tr!("common.none"));
                        for (label, t) in options {
                            ui.selectable_value(selected, Some(t), label);
                        }
                    })
                    .response
            });
            if let Some(t) = selected {
                fields(ui, t, units, angular);
            }
        });
    }
}

pub(super) fn menu(
    ui: &mut egui::Ui,
    selected: &mut Option<Tolerance>,
    units: UnitSettings,
    angular: bool,
    general: Option<Tolerance>,
) {
    ui.menu_button(tr!("drawings.tolerance"), |ui| {
        ui.set_width(224.);
        ui.radio_value(selected, None, tr!("drawings.use_general_tolerance"));
        ui.radio_value(selected, Some(Off), tr!("common.none"));
        let seed = selected.filter(|t| *t != Off).or(general);
        for (label, option) in choices(units, angular, seed) {
            ui.radio_value(selected, Some(option), label);
        }
        if let Some(tolerance) = selected
            && *tolerance != Off
        {
            ui.separator();
            fields(ui, tolerance, units, angular);
        }
    });
}

pub(super) fn edge_menu(
    ui: &mut egui::Ui,
    sheet: &mut DrawingSheet,
    view: u32,
    orientation: u8,
    edge: DrawingEdge,
    page: &page::Page,
) {
    let records = &mut sheet.edge_tolerances;
    let index = records
        .iter()
        .position(|r| (r.view, r.orientation, r.edge) == (view, orientation, edge));
    let mut selected = index.map(|i| records[i].tolerance);
    menu(ui, &mut selected, page.units, false, page.tolerances.length);
    match (index, selected) {
        (Some(i), Some(tolerance)) => records[i].tolerance = tolerance,
        (Some(i), None) => {
            records.remove(i);
        }
        (None, Some(tolerance)) => records.push(DrawingEdgeTolerance {
            view,
            orientation,
            edge,
            tolerance,
        }),
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_tolerance_defaults_are_project_specific_and_legacy_dimensions_inherit() {
        let mut set: DrawingSet = serde_json::from_str("{}").unwrap();
        assert_eq!(set.tolerances, DrawingTolerances::default());
        assert!(
            serde_json::to_value(&set)
                .unwrap()
                .get("tolerances")
                .is_none()
        );
        set.tolerances = DrawingTolerances {
            length: Some(Limits {
                upper: 0.002,
                lower: 0.001,
            }),
            angle: Some(Symmetric(0.5)),
        };
        let general = set.tolerances;
        assert_eq!(general.resolve(DrawingTool::Angle, None), general.angle);
        assert_eq!(general.resolve(DrawingTool::Edge, None), general.length);
        assert_eq!(general.resolve(DrawingTool::Horizontal, Some(Off)), None);
        assert_eq!(
            general.resolve(DrawingTool::Angle, Some(Symmetric(0.1))),
            Some(Symmetric(0.1))
        );
        for kind in [
            DrawingTool::Center,
            DrawingTool::Leader,
            DrawingTool::PartIndicator,
        ] {
            assert_eq!(general.resolve(kind, None), None);
        }
        assert_eq!(
            DrawingSet::default().tolerances,
            DrawingTolerances::default()
        );
    }

    #[test]
    fn drawings_tolerance_tracks_real_units_and_the_nominal_measurement() {
        let mut units = UnitSettings::default();
        units.precision.length = Some(0);
        assert_eq!(length(units, 0.204, None), units.format_length(0.204));
        assert_eq!(
            length(units, 0.204, Some(Symmetric(0.0005))),
            "0.2040 ±0.0005 m"
        );
        units.length = LengthUnit::Millimeters;
        let pair = Asymmetric {
            upper: 0.0005,
            lower: 0.0002,
        };
        assert_eq!(length(units, 0.204, Some(pair)), "204.0 +0.5/-0.2 mm");
        let limits = Some(Limits {
            upper: 0.0005,
            lower: 0.,
        });
        assert_eq!(length(units, 0.204, limits), "204.0 - 204.5 mm");
        assert_eq!(length(units, 0.210, limits), "210.0 - 210.5 mm");
        assert_eq!(
            length(units, 0.016, Some(rescale(pair, 0.5))),
            "16.00 +0.25/-0.1 mm"
        );
        assert_eq!(angle(units, 90., Some(Symmetric(0.1))), "90.00° ±0.1°");
        units.angle = benchup_core::AngleUnit::Gradians;
        assert_eq!(angle(units, 90., Some(Symmetric(0.09))), "100.00 ±0.1 gon");
    }

    #[test]
    fn drawings_tolerance_fractional_inches_keep_fine_deviations() {
        let inch = LengthUnit::Inches.factor();
        let units = UnitSettings {
            length: LengthUnit::Feet,
            length_format: LengthFormat::Fractional,
            fraction_denominator: 8,
            ..Default::default()
        };
        for (value, expected) in [
            (INCH_STEP, "1/64"),
            (inch / 16., "1/16"),
            (inch * 0.004, "0.004"),
        ] {
            assert_eq!(inch_input(value), expected);
            let parsed = precision::length(&inch_input(value), LengthUnit::Inches).unwrap();
            assert!((parsed - value).abs() < 1e-10);
        }
        let length_ft = |value| length(units, inch * 15., Some(Symmetric(value * inch)));
        assert_eq!(length_ft(1. / 64.), "1 ft 3 in ±1/64 in");
        assert_eq!(length_ft(0.004), "15.000 ±0.004 in");
    }
}
