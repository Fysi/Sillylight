use std::{panic, sync::Once};
use worker::{
    console_error,
    js_sys::{Reflect, global},
    wasm_bindgen::JsValue,
};

/// Logs where a panic happened, never its message, which can quote a pin or a postcode.
///
/// This replaces the `worker` crate's own hook, which logs the message.
pub fn watch() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        panic::set_hook(Box::new(|info| {
            let at = info.location().map(|at| format!("{}:{}", at.file(), at.line()));
            console_error!("{}", serde_json::json!({ "event": "panic", "at": at }));
            // The other half of the hook we replaced: the crate's JavaScript sees this and starts a new instance
            // for the next request.
            if let Ok(state) = Reflect::get(&global(), &"__worker_init_state".into()) {
                let _ = Reflect::set(&state, &"criticalError".into(), &JsValue::TRUE);
            }
        }));
    });
}
