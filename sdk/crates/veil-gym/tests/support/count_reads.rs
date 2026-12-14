use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use veil_vault::{ProviderError, Secret, SecretSource};

pub struct CountReads<S> {
    pub source: S,
    pub count: Arc<AtomicUsize>,
}

impl<S: SecretSource> SecretSource for CountReads<S> {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        self.count.fetch_add(1, Ordering::Relaxed);
        self.source.read()
    }
}
