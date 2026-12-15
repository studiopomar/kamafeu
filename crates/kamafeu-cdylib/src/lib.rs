//! Thin `cdylib` entrypoint crate for Android and WebAssembly builds.
//!
//! Keeping the `cdylib` target out of the root `kamafeu` desktop crate avoids
//! linking a dynamic library on every desktop build and allows incremental
//! compilation in `[profile.dev]`.

pub use kamafeu::{APP_CODENAME, APP_VERSION};

#[cfg(target_os = "android")]
use android_activity::AndroidApp;

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: AndroidApp) {
    use eframe::NativeOptions;
    use winit::platform::android::EventLoopBuilderExtAndroid;

    let mut options = NativeOptions::default();
    options.event_loop_builder = Some(Box::new(move |builder| {
        builder.with_android_app(app);
    }));

    if let Err(error) = eframe::run_native(
        &format!("Kamafeu Studio v{} ({})", APP_VERSION, APP_CODENAME),
        options,
        Box::new(|cc| Ok(Box::new(kamafeu::gui::KamafeuStudioApp::new(cc)))),
    ) {
        eprintln!("Falha ao iniciar Kamafeu Studio no Android: {error}");
    }
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub async fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Info);

    let web_options = eframe::WebOptions::default();

    let document = web_sys::window()
        .and_then(|win| win.document())
        .ok_or_else(|| JsValue::from_str("No document found"))?;
    let canvas = document
        .get_element_by_id("kamafeu_canvas")
        .ok_or_else(|| JsValue::from_str("Canvas 'kamafeu_canvas' not found in HTML"))?
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .map_err(|_| JsValue::from_str("Element is not a canvas"))?;

    eframe::WebRunner::new()
        .start(
            canvas,
            web_options,
            Box::new(|cc| Ok(Box::new(kamafeu::gui::KamafeuStudioApp::new(cc)))),
        )
        .await
        .map_err(|e| JsValue::from_str(&format!("Failed to start eframe: {e:?}")))?;

    if let Some(callback) =
        js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("kamafeuWasmStarted"))
            .ok()
            .and_then(|value| value.dyn_into::<js_sys::Function>().ok())
    {
        let _ = callback.call0(&JsValue::NULL);
    }

    Ok(())
}
