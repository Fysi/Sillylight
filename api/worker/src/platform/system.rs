use sl_core::ports::{Clock, IdSource};
use std::fmt::Write;
use wasm_bindgen::prelude::wasm_bindgen;
use worker::Date;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = crypto, js_name = randomUUID)]
    fn random_uuid() -> String;
    #[wasm_bindgen(js_namespace = crypto, js_name = getRandomValues)]
    fn fill_with_random(bytes: &mut [u8]);
}

/// The Workers clock, which only moves when I/O completes, and random source.
pub struct System;

impl Clock for System {
    fn millis(&self) -> i64 {
        i64::try_from(Date::now().as_millis()).unwrap_or(i64::MAX)
    }
}

impl IdSource for System {
    fn new_id(&self) -> String {
        random_uuid()
    }

    fn new_secret(&self) -> String {
        let mut bytes = [0; 32];
        fill_with_random(&mut bytes);
        bytes.iter().fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
    }
}
