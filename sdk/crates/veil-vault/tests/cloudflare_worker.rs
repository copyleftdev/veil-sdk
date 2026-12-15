//! Run the Cloudflare adapter on its supported architecture using synthetic JS bindings.
#![cfg(all(target_arch = "wasm32", feature = "cloudflare-workers"))]

use js_sys::{Object, Reflect};
use veil_vault::{ProviderError, SecretSource, cloudflare::CloudflareSecret};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen(
    inline_js = "export function fakeStore(value) { return { get: async () => value }; }"
)]
extern "C" {
    #[wasm_bindgen(js_name = fakeStore)]
    fn fake_store(value: &JsValue) -> JsValue;
}

#[wasm_bindgen_test]
async fn reads_bindings_and_redacts_debug_output() {
    let env = Object::new();
    let key = JsValue::from_str("fixture-binding");
    let source = CloudflareSecret::new(env.clone().into(), "fixture-binding");
    assert_eq!(format!("{source:?}"), "CloudflareSecret(<binding>)");
    assert_eq!(source.read().await.unwrap_err(), ProviderError::Unavailable);

    let value = JsValue::from_str("synthetic-value");
    for binding in [&value, &fake_store(&value)] {
        Reflect::set(&env, &key, binding).unwrap();
        assert_eq!(source.read().await.unwrap().expose(), "synthetic-value");
    }
    Reflect::set(&env, &key, &fake_store(&JsValue::NULL)).unwrap();
    assert_eq!(
        source.read().await.unwrap_err(),
        ProviderError::InvalidValue
    );
}
