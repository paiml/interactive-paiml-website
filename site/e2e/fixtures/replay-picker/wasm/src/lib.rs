//! Replay file picker probe: on `change` of `#replay`, read the picked `File` in the browser
//! (`Blob.arrayBuffer`), hash it with SHA-256 and write the hex digest to `#out`.

use sha2::{Digest, Sha256};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Blob, Event, HtmlInputElement};

/// The boot module the page loads; `emit-boot` writes it to `pkg/boot.js`.
pub const BOOT_JS: &str = "import init from \"./replay_picker_web.js\";\ninit();\n";

async fn digest(blob: Blob) -> Result<String, JsValue> {
    let buf = wasm_bindgen_futures::JsFuture::from(blob.array_buffer()).await?;
    let hash = Sha256::digest(js_sys::Uint8Array::new(&buf).to_vec());
    Ok(hash.iter().map(|b| format!("{b:02x}")).collect())
}

#[wasm_bindgen(start)]
pub fn start() {
    let doc = web_sys::window()
        .and_then(|w| w.document())
        .expect("document");
    let input = doc.get_element_by_id("replay").expect("#replay");
    let input: HtmlInputElement = input.dyn_into().expect("#replay is an input");
    let out = doc.get_element_by_id("out").expect("#out");
    let picked = input.clone();
    let on_change = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        let Some(file) = picked.files().and_then(|f| f.get(0)) else {
            return;
        };
        let out = out.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let text = match digest(file.into()).await {
                Ok(hex) => format!("sha256={hex}"),
                Err(e) => format!("error={e:?}"),
            };
            out.set_text_content(Some(&text));
        });
    });
    let listener = on_change.as_ref().unchecked_ref();
    input
        .add_event_listener_with_callback("change", listener)
        .expect("listen");
    on_change.forget();
}
