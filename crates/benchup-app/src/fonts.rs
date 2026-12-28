use eframe::egui::FontData;

/// The interface font, with a weight axis from 400 to 600 and tabular digits.
/// See `scripts/subset_ui_font.py`.
pub(crate) static INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-UI.ttf");

/// Embedded in PDF exports, and the interface fallback for Greek and Cyrillic.
pub(crate) static ROBOTO: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cjk() -> Option<&'static FontData> {
    static FONT: std::sync::LazyLock<FontData> = std::sync::LazyLock::new(|| {
        FontData::from_static(include_bytes!(
            "../../../assets/fonts/NotoSansSC-Regular.otf"
        ))
    });
    Some(&FONT)
}

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::{cjk, cjk_for_pdf, cjk_is_full, contains_cjk, load_cjk, store_cjk};

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::FontData;
    use benchup_core::tr;
    use js_sys::{Promise, Uint8Array};
    use skrifa::MetadataProvider;
    use std::sync::OnceLock;
    use wasm_bindgen::{JsCast, prelude::wasm_bindgen};

    static CJK_UI: OnceLock<FontData> = OnceLock::new();
    static CJK_FULL: OnceLock<FontData> = OnceLock::new();

    #[wasm_bindgen(module = "/src/web_assets.mjs")]
    extern "C" {
        #[wasm_bindgen(js_name = fetchCjkFont)]
        fn fetch_cjk_font(full: bool) -> Promise;
    }

    pub(crate) fn cjk() -> Option<&'static FontData> {
        CJK_FULL.get().or_else(|| CJK_UI.get())
    }

    pub(crate) fn cjk_is_full() -> bool {
        CJK_FULL.get().is_some()
    }

    pub(crate) fn contains_cjk(text: &str) -> bool {
        text.chars().any(|ch| {
            matches!(ch as u32,
            0x1100..=0x11ff | 0x2e80..=0x31ff | 0x3200..=0x9fff |
            0xa960..=0xa97f | 0xac00..=0xd7ff | 0xf900..=0xfaff |
            0xfe10..=0xfe6f | 0xff00..=0xffef | 0x16fe0..=0x18dff |
            0x1aff0..=0x1b16f | 0x20000..=0x323af)
        })
    }

    pub(crate) async fn cjk_for_pdf<'a>(
        texts: impl IntoIterator<Item = &'a str>,
        chinese: bool,
    ) -> Result<Option<&'static FontData>, String> {
        let latin = skrifa::FontRef::new(super::ROBOTO).expect("bundled Roboto");
        let glyphs = latin.charmap();
        let mut required = texts
            .into_iter()
            .flat_map(str::chars)
            .filter(|&ch| ch > '\u{ff}' && !ch.is_whitespace() && glyphs.map(ch).is_none())
            .peekable();
        if !chinese && required.peek().is_none() {
            return Ok(None);
        }
        let font = load_cjk(false).await?;
        if let Some(full) = CJK_FULL.get() {
            return Ok(Some(full));
        }
        let face = skrifa::FontRef::new(font.bytes()).expect("validated Noto Sans SC");
        let subset = face.charmap();
        if required.all(|ch| subset.map(ch).is_some()) {
            Ok(Some(font))
        } else {
            load_cjk(true).await.map(Some)
        }
    }

    pub(crate) fn store_cjk(bytes: Uint8Array, full: bool) -> Result<&'static FontData, String> {
        let slot = if full { &CJK_FULL } else { &CJK_UI };
        if let Some(font) = slot.get() {
            return Ok(font);
        }
        let data = bytes.to_vec();
        skrifa::FontRef::new(&data).map_err(|_| load_error())?;
        Ok(slot.get_or_init(|| FontData::from_owned(data)))
    }

    pub(crate) async fn load_cjk(full: bool) -> Result<&'static FontData, String> {
        let cached = if full { CJK_FULL.get() } else { cjk() };
        if let Some(font) = cached {
            return Ok(font);
        }
        let bytes = wasm_bindgen_futures::JsFuture::from(fetch_cjk_font(full))
            .await
            .and_then(|value| value.dyn_into::<Uint8Array>())
            .map_err(|_| load_error())?;
        store_cjk(bytes, full)
    }

    fn load_error() -> String {
        tr!(
            "estimate_pdf.could_not_load_report_font",
            error = "Noto Sans SC"
        )
        .into()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use skrifa::{FontRef, MetadataProvider};

    #[test]
    fn cjk_subset_covers_the_chinese_catalog_and_defers_uncommon_glyphs() {
        let catalog: serde_json::Value =
            serde_json::from_str(include_str!("../../../assets/i18n/zh_CN.json")).unwrap();
        let subset =
            FontRef::new(include_bytes!("../../../assets/fonts/NotoSansSC-UI.otf")).unwrap();
        let full = FontRef::new(super::cjk().unwrap().bytes()).unwrap();
        let subset = subset.charmap();
        let full = full.charmap();
        let texts =
            catalog
                .as_object()
                .unwrap()
                .values()
                .flat_map(|value| match value.as_object() {
                    Some(forms) => forms.values().filter_map(|form| form.as_str()).collect(),
                    None => value.as_str().into_iter().collect::<Vec<_>>(),
                });
        for ch in texts.flat_map(str::chars) {
            if full.map(ch).is_some() {
                assert!(subset.map(ch).is_some(), "missing CJK UI glyph {ch}");
            }
        }
        assert!(subset.map('龘').is_none());
        assert!(full.map('龘').is_some());
    }
}
