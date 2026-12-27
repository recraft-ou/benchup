//! Plain text copy shared by part menus and CNC.
use super::*;

// eframe uses navigator.clipboard, which is absent on HTTP previews.
// Supply only the requested text during this user-initiated copy event.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(inline_js = "
export function copyPartText(value) {
    if (window.isSecureContext) return false;
    const write = event => {
        event.clipboardData.setData('text/plain', value);
        event.preventDefault();
        event.stopImmediatePropagation();
    };
    window.addEventListener('copy', write, true);
    try {
        return document.execCommand('copy');
    } finally {
        window.removeEventListener('copy', write, true);
    }
}
")]
extern "C" {
    #[wasm_bindgen(catch, js_name = copyPartText)]
    fn copy_part_text(value: &str) -> Result<bool, wasm_bindgen::JsValue>;
}

pub(super) fn copy_text(ctx: &egui::Context, value: &str) {
    #[cfg(target_arch = "wasm32")]
    if copy_part_text(value).unwrap_or(false) {
        return;
    }
    ctx.copy_text(value.to_owned());
}
