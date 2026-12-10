//! Read a deployment secret or an account Secrets Store binding in its owning Workers isolate.
use crate::{ProviderError, Secret, SecretSource};
use js_sys::{Promise, Reflect};
use send_wrapper::SendWrapper;
use std::{future::Future, pin::Pin};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    type StoreBinding;
    #[wasm_bindgen(method, structural, catch)]
    fn get(this: &StoreBinding) -> Result<Promise, JsValue>;
}

/// Bind a trusted Worker environment and binding name. The lookup runs at grant release time.
pub struct CloudflareSecret {
    env: SendWrapper<JsValue>,
    name: String,
}

impl CloudflareSecret {
    pub fn new(env: JsValue, name: impl Into<String>) -> Self {
        Self {
            env: SendWrapper::new(env),
            name: name.into(),
        }
    }
}

impl std::fmt::Debug for CloudflareSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CloudflareSecret(<binding>)")
    }
}

impl SecretSource for CloudflareSecret {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(SendWrapper::new(async {
            let binding = Reflect::get(&self.env, &JsValue::from_str(&self.name))
                .map_err(|_| ProviderError::Unavailable)?;
            if let Some(text) = binding.as_string() {
                return Ok(Secret::new(text));
            }
            if !binding.is_object() {
                return Err(ProviderError::Unavailable);
            }
            let promise = binding
                .unchecked_ref::<StoreBinding>()
                .get()
                .map_err(|_| ProviderError::Unavailable)?;
            let value = JsFuture::from(promise)
                .await
                .map_err(|_| ProviderError::Unavailable)?;
            value
                .as_string()
                .map(Secret::new)
                .ok_or(ProviderError::InvalidValue)
        }))
    }
}
