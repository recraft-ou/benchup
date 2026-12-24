//! One currency preference and one price format for catalogs and estimates.
use benchup_core::tr;
#[cfg(test)]
use crate::test_ui::ContextExt as _;
use super::searchable_selector::{Choice, SearchableSelector};
use eframe::egui;

pub(super) const DEFAULT: &str = "USD";
pub(super) const RESULTS_SCROLL_KEY: &str = "settings/stock/currency/results";

struct Currency {
    code: &'static str,
    decimals: usize,
    name: fn() -> &'static str,
}

impl Currency {
    fn label(&self) -> String {
        tr!(
            "currency.code_and_name",
            code = self.code,
            name = (self.name)()
        )
    }
}

macro_rules! currency {
    ($code:literal, $decimals:literal, $key:tt) => {
        Currency {
            code: $code,
            decimals: $decimals,
            name: || tr!($key),
        }
    };
}

// SIX ISO 4217 List One (2026-09-17), excluding fund and non-currency codes.
// Display names are localized in assets/i18n, based on Unicode CLDR 48.
static CURRENCIES: &[Currency] = &[
    currency!("AED", 2, "currency.uae_dirham"),
    currency!("AFN", 2, "currency.afn"),
    currency!("ALL", 2, "currency.all"),
    currency!("AMD", 2, "currency.amd"),
    currency!("AOA", 2, "currency.aoa"),
    currency!("ARS", 2, "currency.ars"),
    currency!("AUD", 2, "currency.australian_dollar"),
    currency!("AWG", 2, "currency.awg"),
    currency!("AZN", 2, "currency.azn"),
    currency!("BAM", 2, "currency.bam"),
    currency!("BBD", 2, "currency.bbd"),
    currency!("BDT", 2, "currency.bdt"),
    currency!("BHD", 3, "currency.bhd"),
    currency!("BIF", 0, "currency.bif"),
    currency!("BMD", 2, "currency.bmd"),
    currency!("BND", 2, "currency.bnd"),
    currency!("BOB", 2, "currency.bob"),
    currency!("BRL", 2, "currency.brazilian_real"),
    currency!("BSD", 2, "currency.bsd"),
    currency!("BTN", 2, "currency.btn"),
    currency!("BWP", 2, "currency.bwp"),
    currency!("BYN", 2, "currency.byn"),
    currency!("BZD", 2, "currency.bzd"),
    currency!("CAD", 2, "currency.canadian_dollar"),
    currency!("CDF", 2, "currency.cdf"),
    currency!("CHF", 2, "currency.swiss_franc"),
    currency!("CLP", 0, "currency.chilean_peso"),
    currency!("CNY", 2, "currency.chinese_yuan"),
    currency!("COP", 2, "currency.colombian_peso"),
    currency!("CRC", 2, "currency.crc"),
    currency!("CUP", 2, "currency.cup"),
    currency!("CVE", 2, "currency.cve"),
    currency!("CZK", 2, "currency.czech_koruna"),
    currency!("DJF", 0, "currency.djf"),
    currency!("DKK", 2, "currency.danish_krone"),
    currency!("DOP", 2, "currency.dop"),
    currency!("DZD", 2, "currency.dzd"),
    currency!("EGP", 2, "currency.egp"),
    currency!("ERN", 2, "currency.ern"),
    currency!("ETB", 2, "currency.etb"),
    currency!("EUR", 2, "currency.euro"),
    currency!("FJD", 2, "currency.fjd"),
    currency!("FKP", 2, "currency.fkp"),
    currency!("GBP", 2, "currency.british_pound"),
    currency!("GEL", 2, "currency.gel"),
    currency!("GHS", 2, "currency.ghs"),
    currency!("GIP", 2, "currency.gip"),
    currency!("GMD", 2, "currency.gmd"),
    currency!("GNF", 0, "currency.gnf"),
    currency!("GTQ", 2, "currency.gtq"),
    currency!("GYD", 2, "currency.gyd"),
    currency!("HKD", 2, "currency.hong_kong_dollar"),
    currency!("HNL", 2, "currency.hnl"),
    currency!("HTG", 2, "currency.htg"),
    currency!("HUF", 2, "currency.hungarian_forint"),
    currency!("IDR", 2, "currency.indonesian_rupiah"),
    currency!("ILS", 2, "currency.israeli_shekel"),
    currency!("INR", 2, "currency.indian_rupee"),
    currency!("IQD", 3, "currency.iqd"),
    currency!("IRR", 2, "currency.irr"),
    currency!("ISK", 0, "currency.isk"),
    currency!("JMD", 2, "currency.jmd"),
    currency!("JOD", 3, "currency.jod"),
    currency!("JPY", 0, "currency.japanese_yen"),
    currency!("KES", 2, "currency.kes"),
    currency!("KGS", 2, "currency.kgs"),
    currency!("KHR", 2, "currency.khr"),
    currency!("KMF", 0, "currency.kmf"),
    currency!("KPW", 2, "currency.kpw"),
    currency!("KRW", 0, "currency.south_korean_won"),
    currency!("KWD", 3, "currency.kwd"),
    currency!("KYD", 2, "currency.kyd"),
    currency!("KZT", 2, "currency.kzt"),
    currency!("LAK", 2, "currency.lak"),
    currency!("LBP", 2, "currency.lbp"),
    currency!("LKR", 2, "currency.lkr"),
    currency!("LRD", 2, "currency.lrd"),
    currency!("LSL", 2, "currency.lsl"),
    currency!("LYD", 3, "currency.lyd"),
    currency!("MAD", 2, "currency.mad"),
    currency!("MDL", 2, "currency.mdl"),
    currency!("MGA", 2, "currency.mga"),
    currency!("MKD", 2, "currency.mkd"),
    currency!("MMK", 2, "currency.mmk"),
    currency!("MNT", 2, "currency.mnt"),
    currency!("MOP", 2, "currency.mop"),
    currency!("MRU", 2, "currency.mru"),
    currency!("MUR", 2, "currency.mur"),
    currency!("MVR", 2, "currency.mvr"),
    currency!("MWK", 2, "currency.mwk"),
    currency!("MXN", 2, "currency.mexican_peso"),
    currency!("MYR", 2, "currency.malaysian_ringgit"),
    currency!("MZN", 2, "currency.mzn"),
    currency!("NAD", 2, "currency.nad"),
    currency!("NGN", 2, "currency.ngn"),
    currency!("NIO", 2, "currency.nio"),
    currency!("NOK", 2, "currency.norwegian_krone"),
    currency!("NPR", 2, "currency.npr"),
    currency!("NZD", 2, "currency.new_zealand_dollar"),
    currency!("OMR", 3, "currency.omr"),
    currency!("PAB", 2, "currency.pab"),
    currency!("PEN", 2, "currency.pen"),
    currency!("PGK", 2, "currency.pgk"),
    currency!("PHP", 2, "currency.philippine_peso"),
    currency!("PKR", 2, "currency.pkr"),
    currency!("PLN", 2, "currency.polish_zloty"),
    currency!("PYG", 0, "currency.pyg"),
    currency!("QAR", 2, "currency.qar"),
    currency!("RON", 2, "currency.romanian_leu"),
    currency!("RSD", 2, "currency.rsd"),
    currency!("RUB", 2, "currency.rub"),
    currency!("RWF", 0, "currency.rwf"),
    currency!("SAR", 2, "currency.saudi_riyal"),
    currency!("SBD", 2, "currency.sbd"),
    currency!("SCR", 2, "currency.scr"),
    currency!("SDG", 2, "currency.sdg"),
    currency!("SEK", 2, "currency.swedish_krona"),
    currency!("SGD", 2, "currency.singapore_dollar"),
    currency!("SHP", 2, "currency.shp"),
    currency!("SLE", 2, "currency.sle"),
    currency!("SOS", 2, "currency.sos"),
    currency!("SRD", 2, "currency.srd"),
    currency!("SSP", 2, "currency.ssp"),
    currency!("STN", 2, "currency.stn"),
    currency!("SVC", 2, "currency.svc"),
    currency!("SYP", 2, "currency.syp"),
    currency!("SZL", 2, "currency.szl"),
    currency!("THB", 2, "currency.thai_baht"),
    currency!("TJS", 2, "currency.tjs"),
    currency!("TMT", 2, "currency.tmt"),
    currency!("TND", 3, "currency.tnd"),
    currency!("TOP", 2, "currency.top"),
    currency!("TRY", 2, "currency.turkish_lira"),
    currency!("TTD", 2, "currency.ttd"),
    currency!("TWD", 2, "currency.taiwan_dollar"),
    currency!("TZS", 2, "currency.tzs"),
    currency!("UAH", 2, "currency.uah"),
    currency!("UGX", 0, "currency.ugx"),
    currency!("USD", 2, "currency.us_dollar"),
    currency!("UYU", 2, "currency.uyu"),
    currency!("UZS", 2, "currency.uzs"),
    currency!("VED", 2, "currency.ved"),
    currency!("VES", 2, "currency.ves"),
    currency!("VND", 0, "currency.vietnamese_dong"),
    currency!("VUV", 0, "currency.vuv"),
    currency!("WST", 2, "currency.wst"),
    currency!("XAF", 0, "currency.xaf"),
    currency!("XCD", 2, "currency.xcd"),
    currency!("XCG", 2, "currency.xcg"),
    currency!("XOF", 0, "currency.xof"),
    currency!("XPF", 0, "currency.xpf"),
    currency!("YER", 2, "currency.yer"),
    currency!("ZAR", 2, "currency.south_african_rand"),
    currency!("ZMW", 2, "currency.zmw"),
    currency!("ZWG", 2, "currency.zwg"),
];

fn find_currency(value: &str) -> Option<&'static Currency> {
    CURRENCIES
        .iter()
        .find(|entry| entry.code.eq_ignore_ascii_case(value))
}

fn resolve_symbol(value: &str) -> &str {
    match value.trim() {
        "" | "$" | "US$" => DEFAULT,
        "C$" | "CA$" => "CAD",
        "€" => "EUR",
        "£" => "GBP",
        "A$" | "AU$" => "AUD",
        "NZ$" => "NZD",
        "¥" | "JP¥" => "JPY",
        "CN¥" => "CNY",
        "HK$" => "HKD",
        "S$" | "SG$" => "SGD",
        "₹" => "INR",
        "₩" => "KRW",
        "R$" => "BRL",
        value => value,
    }
}

// Saved preferences used to allow arbitrary text. Normalize known codes and
// symbols while retaining custom currency values.
pub(super) fn code(value: &str) -> &str {
    let value = resolve_symbol(value);
    find_currency(value).map_or(value, |entry| entry.code)
}

pub(super) fn normalize(value: &mut String) {
    let normalized = code(value);
    if normalized != value.as_str() {
        *value = normalized.to_owned();
    }
}

pub(super) fn decimals(value: &str) -> usize {
    find_currency(resolve_symbol(value)).map_or(2, |entry| entry.decimals)
}

pub(super) fn format_value(currency: &str, amount: f64) -> String {
    let precision = decimals(currency);
    let text = format!("{amount:.precision$}");
    // An empty sum or a tiny negative amount would otherwise read "-0.00".
    match text.strip_prefix('-') {
        Some(digits) if digits.chars().all(|ch| ch == '0' || ch == '.') => digits.to_owned(),
        _ => text,
    }
}

pub(super) fn price_input<'a>(currency: &str, value: &'a mut f64) -> egui::DragValue<'a> {
    let decimals = decimals(currency);
    egui::DragValue::new(value)
        .range(0. ..=1e9)
        .speed(if decimals == 0 { 1. } else { 0.1 })
        .fixed_decimals(decimals)
        .prefix(format!("{} ", code(currency)))
}

pub(super) fn selector(
    ui: &mut egui::Ui,
    currency: &mut String,
    filter: &mut String,
) -> egui::Response {
    selector_with_width(ui, currency, filter, 220.)
}

pub(super) fn selector_with_width(
    ui: &mut egui::Ui,
    currency: &mut String,
    filter: &mut String,
    width: f32,
) -> egui::Response {
    let current = resolve_symbol(currency);
    let mut choices = Vec::with_capacity(CURRENCIES.len() + 1);
    let selected = match find_currency(current) {
        Some(entry) => entry.label(),
        None => {
            choices.push(Choice::new(current.to_owned(), current));
            current.to_owned()
        }
    };
    choices.extend(
        CURRENCIES
            .iter()
            .map(|entry| Choice::new(entry.code.to_owned(), entry.label())),
    );
    SearchableSelector {
        id_salt: egui::IdSalt::new("settings_material_currency"),
        scroll_key: RESULTS_SCROLL_KEY,
        selected: egui::Atoms::new(selected),
        width,
        popup_width: 220.,
        hint: tr!("currency.search_code_or_name"),
        empty_text: tr!("currency.no_currencies_match_your_search"),
    }
    .show(ui, currency, filter, choices)
    .response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        currency: &mut String,
        filter: &mut String,
        events: Vec<egui::Event>,
    ) -> (egui::Pos2, Vec<(String, egui::Pos2)>) {
        fn collect(shape: &egui::Shape, labels: &mut Vec<(String, egui::Pos2)>) {
            match shape {
                egui::Shape::Text(text) => labels.push((
                    text.galley.job.text.clone(),
                    text.pos + text.galley.rect.center().to_vec2(),
                )),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect(shape, labels);
                    }
                }
                _ => {}
            }
        }
        let mut center = egui::Pos2::ZERO;
        let output = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600., 500.),
                )),
                events,
                ..Default::default()
            },
            |ui| center = selector(ui, currency, filter).rect.center(),
        );
        let mut labels = Vec::new();
        for shape in &output.shapes {
            collect(&shape.shape, &mut labels);
        }
        (center, labels)
    }

    fn click(ctx: &egui::Context, currency: &mut String, filter: &mut String, pos: egui::Pos2) {
        for pressed in [true, false] {
            frame(
                ctx,
                currency,
                filter,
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
    }

    #[test]
    fn focused_search_and_popup_keep_their_size_across_repaints() {
        for theme in [egui::ThemePreference::Light, egui::ThemePreference::Dark] {
            for query in [
                "",
                "dollar",
                "a very long search with no matching currencies",
            ] {
                let ctx = egui::Context::default();
                crate::theme::apply(&ctx);
                ctx.set_theme(theme);
                ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
                let mut currency = "USD".to_owned();
                let mut filter = query.to_owned();
                frame(&ctx, &mut currency, &mut filter, vec![]);
                let (center, _) = frame(&ctx, &mut currency, &mut filter, vec![]);
                click(&ctx, &mut currency, &mut filter, center);
                for _ in 0..3 {
                    frame(&ctx, &mut currency, &mut filter, vec![]);
                }
                let search_id = ctx.memory(|memory| memory.focused()).unwrap();
                let search = ctx.read_response(search_id).unwrap();
                let search_size = search.rect.size();
                let popup_id = search.layer_id.id;
                let popup_size = ctx
                    .memory(|memory| memory.area_rect(popup_id))
                    .unwrap()
                    .size();
                for _ in 0..90 {
                    frame(&ctx, &mut currency, &mut filter, vec![]);
                    assert_eq!(ctx.memory(|memory| memory.focused()), Some(search_id));
                    let current_search = ctx.read_response(search_id).unwrap().rect.size();
                    let current_popup = ctx
                        .memory(|memory| memory.area_rect(popup_id))
                        .unwrap()
                        .size();
                    for (name, current, initial) in [
                        ("search", current_search, search_size),
                        ("popup", current_popup, popup_size),
                    ] {
                        assert!(
                            (current.x - initial.x).abs() <= 1.
                                && (current.y - initial.y).abs() <= 1.,
                            "{name} grew while focused: {initial:?} → {current:?} ({theme:?}, {query:?})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn scrolling_results_keeps_search_pinned_and_does_not_snap_back() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        // Start at the top so the wheel can scroll downward regardless of
        // egui automatically revealing the selected currency on open.
        let mut currency = "AED".to_owned();
        let mut filter = String::new();
        frame(&ctx, &mut currency, &mut filter, vec![]);
        let (center, _) = frame(&ctx, &mut currency, &mut filter, vec![]);
        click(&ctx, &mut currency, &mut filter, center);
        for _ in 0..3 {
            frame(&ctx, &mut currency, &mut filter, vec![]);
        }
        let search_id = ctx.memory(|memory| memory.focused()).unwrap();
        let search_rect = ctx.read_response(search_id).unwrap().rect;
        let pointer = search_rect.left_bottom() + egui::vec2(30., 80.);
        let (_, before) = frame(&ctx, &mut currency, &mut filter, vec![]);
        frame(
            &ctx,
            &mut currency,
            &mut filter,
            vec![
                egui::Event::PointerMoved(pointer),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    delta: egui::vec2(0., -120.),
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        for _ in 0..30 {
            frame(&ctx, &mut currency, &mut filter, vec![]);
        }
        let (_, labels) = frame(&ctx, &mut currency, &mut filter, vec![]);
        // Track a visible row shared by both frames; clipped rows need not
        // appear in egui's paint output.
        let (scrolled_label, scrolled_pos) = labels
            .iter()
            .find(|(text, pos)| {
                text.contains(" — ")
                    && before
                        .iter()
                        .any(|(old_text, old_pos)| old_text == text && pos.y < old_pos.y - 20.)
            })
            .unwrap_or_else(|| panic!("Results must move: before={before:?}, after={labels:?}"));
        let euro_y = scrolled_pos.y;
        for _ in 0..30 {
            let (_, labels) = frame(&ctx, &mut currency, &mut filter, vec![]);
            let current_y = labels
                .iter()
                .find(|(text, _)| text == scrolled_label)
                .unwrap()
                .1
                .y;
            assert!(
                (current_y - euro_y).abs() <= 1.,
                "Results snapped back while search was focused"
            );
            assert_eq!(ctx.memory(|memory| memory.focused()), Some(search_id));
            let current_search = ctx.read_response(search_id).unwrap().rect;
            assert!(
                (current_search.top() - search_rect.top()).abs() <= 1.,
                "Search must remain pinned"
            );
        }
        assert_eq!(currency, "AED");
        assert!(filter.is_empty());
    }

    #[test]
    fn selector_changes_currency_and_keeps_legacy_custom_choices() {
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        let mut currency = "credits".to_owned();
        let mut filter = String::new();
        frame(&ctx, &mut currency, &mut filter, vec![]);
        let (center, _) = frame(&ctx, &mut currency, &mut filter, vec![]);
        click(&ctx, &mut currency, &mut filter, center);
        let (_, labels) = frame(&ctx, &mut currency, &mut filter, vec![]);
        assert!(labels.iter().any(|(text, _)| text == "credits"));
        let dirham = labels
            .iter()
            .find(|(text, _)| text == "AED — UAE dirham")
            .unwrap()
            .1;
        click(&ctx, &mut currency, &mut filter, dirham);
        assert_eq!(currency, "AED");
        let (_, labels) = frame(&ctx, &mut currency, &mut filter, vec![]);
        assert!(
            labels
                .iter()
                .any(|(text, _)| text == "AED — UAE dirham")
        );
    }

    #[test]
    fn search_matches_codes_and_names_and_enter_selects_the_single_result() {
        for (query, expected, expected_label) in [
            ("cAnAdIaN", "CAD", "CAD — Canadian dollar"),
            (" jPy ", "JPY", "JPY — Japanese yen"),
            ("tanzanian shilling", "TZS", "TZS — Tanzanian shilling"),
        ] {
            let ctx = egui::Context::default();
            ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
            let mut currency = "USD".to_owned();
            let mut filter = String::new();
            frame(&ctx, &mut currency, &mut filter, vec![]);
            let (center, _) = frame(&ctx, &mut currency, &mut filter, vec![]);
            click(&ctx, &mut currency, &mut filter, center);
            frame(&ctx, &mut currency, &mut filter, vec![]);
            frame(
                &ctx,
                &mut currency,
                &mut filter,
                vec![egui::Event::Text(query.into())],
            );
            let (_, labels) = frame(&ctx, &mut currency, &mut filter, vec![]);
            assert_eq!(filter, query);
            assert_eq!(
                currency, "USD",
                "Searching must not change the selected currency"
            );
            assert!(
                labels.iter().any(|(text, _)| text == expected_label),
                "{labels:?}"
            );
            assert!(
                !labels
                    .iter()
                    .any(|(text, _)| text == "AUD — Australian dollar")
            );
            frame(
                &ctx,
                &mut currency,
                &mut filter,
                vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(currency, expected);
            assert_eq!(filter, query);
        }
    }

    #[test]
    fn unmatched_search_can_be_cleared_without_closing_the_picker() {
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        let mut currency = "CAD".to_owned();
        let mut filter = "no-such-currency".to_owned();
        frame(&ctx, &mut currency, &mut filter, vec![]);
        let (center, _) = frame(&ctx, &mut currency, &mut filter, vec![]);
        click(&ctx, &mut currency, &mut filter, center);
        let (_, labels) = frame(&ctx, &mut currency, &mut filter, vec![]);
        assert!(
            labels
                .iter()
                .any(|(text, _)| text == "No currencies match your search.")
        );
        let clear = labels.iter().find(|(text, _)| text == "Clear").unwrap().1;
        click(&ctx, &mut currency, &mut filter, clear);
        let (_, labels) = frame(&ctx, &mut currency, &mut filter, vec![]);
        assert!(filter.is_empty());
        assert_eq!(currency, "CAD");
        assert!(labels.iter().any(|(text, _)| text == "AED — UAE dirham"));
        assert!(labels.iter().any(|(text, _)| text == "AFN — Afghan afghani"));
    }

    #[test]
    fn legacy_currency_values_are_upgraded_without_losing_custom_values() {
        for (saved, expected) in [
            ("$", "USD"),
            ("", "USD"),
            (" cad ", "CAD"),
            ("EUR", "EUR"),
            ("€", "EUR"),
            ("£", "GBP"),
            ("CA$", "CAD"),
            (" R$ ", "BRL"),
            ("ISK", "ISK"),
            (" tzs ", "TZS"),
            (" credits ", "credits"),
        ] {
            let mut value = saved.to_owned();
            normalize(&mut value);
            assert_eq!(value, expected);
            normalize(&mut value);
            assert_eq!(value, expected);
        }
    }

    #[test]
    fn amounts_use_currency_precision_without_repeating_currency() {
        assert_eq!(format_value("USD", 42.5), "42.50");
        assert_eq!(format_value("CAD ", 42.5), "42.50");
        assert_eq!(format_value("€", 42.5), "42.50");
        assert_eq!(format_value("JPY", 1234.), "1234");
        assert_eq!(format_value("KRW", 0.), "0");
        assert_eq!(format_value("TZS", 42.5), "42.50");
        assert_eq!(format_value("XOF", 1234.), "1234");
        assert_eq!(format_value(" kwd ", 12.345), "12.345");
        assert_eq!(format_value("credits", 12.), "12.00");
    }
}
