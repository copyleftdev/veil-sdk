//! The vault holds protected values and releases one only when its grant authorizes the live
//! observation the worker measured. Possessing a handle authorizes nothing (E04): the handle is a
//! random, kind-labeled index (E02), and release runs the reference monitor every time.

use std::{collections::HashMap, future::Future, pin::Pin};

#[cfg(all(feature = "cloudflare-workers", target_arch = "wasm32"))]
pub mod cloudflare;

#[cfg(all(feature = "onepassword-connect", not(target_arch = "wasm32")))]
pub mod onepassword;

#[cfg(feature = "provider-cli")]
pub mod providers;

/// A trusted, operator-configured reference to a single external secret.
pub trait SecretSource: Send + Sync {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>>;
}

/// Diagnostics intentionally exclude provider output and secret locators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderError {
    Unavailable,
    InvalidValue,
    Timeout,
}

#[derive(Debug)]
pub enum ReleaseError<E> {
    Denied(Denied),
    Provider(ProviderError),
    Observation(E),
}

enum Stored {
    Local(Secret),
    External(Box<dyn SecretSource>),
}

impl core::fmt::Debug for Stored {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Stored(<redacted>)")
    }
}

use veil_grant::{Grant, Lease, Observation, Refusal, Sink, Subject};
use zeroize::Zeroize;

/// A protected value. Redacted in `Debug`; zeroized on drop.
pub struct Secret(String);

impl Secret {
    #[must_use]
    pub fn new(value: String) -> Self {
        Self(value)
    }
    #[must_use]
    pub fn into_plaintext(mut self) -> String {
        std::mem::take(&mut self.0)
    }
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}
impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}
impl core::fmt::Debug for Secret {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// No-confusable alphabet (E02): no 0/O, 1/I/L, 5/S.
const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRTUVWXYZ2346789";

/// A session-random handle carrying its kind as a prefix (E02): `MEMBER-XQ7KT`.
///
/// # Panics
/// Panics only if the OS CSPRNG is unavailable, which is not a recoverable condition here.
#[must_use]
pub fn mint_handle(kind: &str) -> String {
    let mut bytes = [0u8; 8];
    getrandom::getrandom(&mut bytes).expect("the OS CSPRNG is available");
    let body: String = bytes
        .iter()
        .map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()]))
        .collect();
    format!("{kind}-{body}")
}

#[derive(Debug)]
struct Entry {
    secret: Stored,
    grant: Grant,
    spent: bool,
}

/// What went wrong releasing a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// No grant exists for this handle.
    UnknownHandle,
    /// A single-use grant was already spent.
    AlreadySpent,
    /// This entry requires asynchronous provider resolution.
    ExternalSource,
    /// The reference monitor refused the live observation.
    Refused(Refusal),
}

#[derive(Debug, Default)]
pub struct Vault {
    entries: HashMap<String, Entry>,
}

impl Vault {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Take custody of `value` for `subject`, bound to `sink` within `lease`, against the page
    /// `digest` the decision will be made on. Returns the handle the model is shown; the value
    /// never leaves except through [`Vault::release`].
    pub fn register(
        &mut self,
        kind: &str,
        subject: Subject,
        value: String,
        sink: Sink,
        digest: veil_grant::Digest,
        lease: Lease,
    ) -> String {
        self.insert(
            kind,
            subject,
            Stored::Local(Secret::new(value)),
            sink,
            digest,
            lease,
        )
    }

    /// Bind a provider reference to the grant. Registration performs no provider I/O.
    pub fn register_source(
        &mut self,
        kind: &str,
        subject: Subject,
        source: impl SecretSource + 'static,
        sink: Sink,
        digest: veil_grant::Digest,
        lease: Lease,
    ) -> String {
        self.insert(
            kind,
            subject,
            Stored::External(Box::new(source)),
            sink,
            digest,
            lease,
        )
    }

    fn insert(
        &mut self,
        kind: &str,
        subject: Subject,
        secret: Stored,
        sink: Sink,
        digest: veil_grant::Digest,
        lease: Lease,
    ) -> String {
        let handle = mint_handle(kind);
        let grant = Grant {
            handle: handle.clone(),
            subject,
            sink,
            digest,
            lease,
        };
        self.entries.insert(
            handle.clone(),
            Entry {
                secret,
                grant,
                spent: false,
            },
        );
        handle
    }

    /// Release the value for `handle`, but only if its grant authorizes `observation`. A
    /// single-use grant is marked spent on success, so a replayed handle is denied next time.
    ///
    /// # Errors
    /// [`Denied`] when the handle is unknown, already spent, or the monitor refuses.
    pub fn release(&mut self, handle: &str, observation: &Observation) -> Result<&Secret, Denied> {
        let (entry, consume) = self.authorized(handle, observation)?;
        let Stored::Local(value) = &entry.secret else {
            return Err(Denied::ExternalSource);
        };
        entry.spent = consume;
        Ok(value)
    }

    fn authorized(
        &mut self,
        handle: &str,
        observation: &Observation,
    ) -> Result<(&mut Entry, bool), Denied> {
        let entry = self.entries.get_mut(handle).ok_or(Denied::UnknownHandle)?;
        if entry.spent {
            return Err(Denied::AlreadySpent);
        }
        let consume = entry
            .grant
            .authorize(observation)
            .map_err(Denied::Refused)?
            .consume;
        Ok((entry, consume))
    }

    /// Resolve a local value immediately, or fetch the remote value and recheck the live sink.
    ///
    /// # Errors
    /// A refused observation, a failed provider read, or an unavailable second measurement.
    pub async fn release_for_fill<E, F: Future<Output = Result<Observation, E>>>(
        &mut self,
        handle: &str,
        observation: &Observation,
        reobserve: impl FnOnce() -> F,
    ) -> Result<Secret, ReleaseError<E>> {
        let (entry, consume) = self
            .authorized(handle, observation)
            .map_err(ReleaseError::Denied)?;
        let value = match &entry.secret {
            Stored::Local(value) => Secret::new(value.expose().to_owned()),
            Stored::External(source) => {
                let value = source.read().await.map_err(ReleaseError::Provider)?;
                let live = reobserve().await.map_err(ReleaseError::Observation)?;
                entry
                    .grant
                    .authorize(&live)
                    .map_err(|e| ReleaseError::Denied(Denied::Refused(e)))?;
                value
            }
        };
        entry.spent = consume;
        Ok(value)
    }

    #[must_use]
    pub fn knows(&self, handle: &str) -> bool {
        self.entries.contains_key(handle)
    }
}
