use js_sys::{Promise, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};

#[wasm_bindgen(module = "/src/web_assets.mjs")]
extern "C" {
    #[wasm_bindgen(js_name = fetchAsset)]
    fn fetch_asset(path: &str) -> Promise;
}

pub(crate) async fn fetch(path: &str) -> Result<Uint8Array, JsValue> {
    wasm_bindgen_futures::JsFuture::from(fetch_asset(path))
        .await?
        .dyn_into()
}
