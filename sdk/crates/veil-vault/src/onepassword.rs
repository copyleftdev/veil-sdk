//! Read one configured field from the current item served by 1Password Connect.
use crate::{ProviderError, Secret, SecretSource};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{fmt, future::Future, pin::Pin, time::Duration};
use zeroize::Zeroizing;

pub struct OnePasswordConnectSecret {
    client: Client,
    request: reqwest::Request,
    token: Secret,
    vault_id: String,
    item_id: String,
    field_id: String,
}

impl fmt::Debug for OnePasswordConnectSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OnePasswordConnectSecret(<redacted>)")
    }
}

#[derive(Deserialize)]
struct VaultRef {
    id: String,
}

#[derive(Deserialize)]
struct Item<'a> {
    id: String,
    vault: VaultRef,
    #[serde(borrow)]
    fields: Vec<Field<'a>>,
}

#[derive(Deserialize)]
struct Field<'a> {
    id: String,
    #[serde(borrow)]
    value: Option<&'a RawValue>,
}

impl OnePasswordConnectSecret {
    /// Configure a Connect server origin and exact vault, item and field IDs.
    ///
    /// # Errors
    /// Returns an error for an invalid origin, identifier, token, or HTTP client.
    pub fn new(
        origin: &str,
        token: Secret,
        vault_id: &str,
        item_id: &str,
        field_id: &str,
    ) -> Result<Self, ProviderError> {
        let invalid = ProviderError::InvalidValue;
        let mut url = Url::parse(origin).map_err(|_| invalid)?;
        let valid_id = |s: &str| {
            s.len() == 26
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        };
        if url.scheme() != "https"
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || url.path() != "/"
            || !valid_id(vault_id)
            || !valid_id(item_id)
            || field_id.is_empty()
            || token.expose().is_empty()
            || !token.expose().bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(invalid);
        }
        url.set_path(&format!("/v1/vaults/{vault_id}/items/{item_id}"));
        let client = Client::builder()
            .https_only(true)
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| ProviderError::Unavailable)?;
        // Freeze the destination before the source enters the vault. A read can only
        // replay this bodyless GET; item contents never participate in URL construction.
        let request = client
            .get(url)
            .header(reqwest::header::ACCEPT, "application/json")
            .build()
            .map_err(|_| invalid)?;
        Ok(Self {
            client,
            request,
            token,
            vault_id: vault_id.into(),
            item_id: item_id.into(),
            field_id: field_id.into(),
        })
    }

    async fn fetch(&self) -> Result<Secret, ProviderError> {
        let transport = |err: reqwest::Error| {
            if err.is_timeout() {
                ProviderError::Timeout
            } else {
                ProviderError::Unavailable
            }
        };
        let request = self.request.try_clone().ok_or(ProviderError::Unavailable)?;
        let mut response = reqwest::RequestBuilder::from_parts(self.client.clone(), request)
            .bearer_auth(self.token.expose())
            .send()
            .await
            .map_err(transport)?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(ProviderError::Unavailable);
        }
        let mut body = Zeroizing::new(Vec::new());
        while let Some(chunk) = response.chunk().await.map_err(transport)? {
            if chunk.len() > (8 * 1024 * 1024) - body.len() {
                return Err(ProviderError::InvalidValue);
            }
            body.extend_from_slice(&chunk);
        }
        let invalid = ProviderError::InvalidValue;
        let item: Item = serde_json::from_slice(&body).map_err(|_| invalid)?;
        if item.id != self.item_id || item.vault.id != self.vault_id {
            return Err(invalid);
        }
        let mut matching = item.fields.iter().filter(|f| f.id == self.field_id);
        let value = matching.next().and_then(|f| f.value).ok_or(invalid)?;
        if matching.next().is_some() {
            return Err(invalid);
        }
        serde_json::from_str(value.get())
            .map(Secret::new)
            .map_err(|_| invalid)
    }
}

impl SecretSource for OnePasswordConnectSecret {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(self.fetch())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VAULT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
    const ITEM: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbb";

    // The simulator returns one HTTP response on loopback. Only this test module
    // substitutes a plain client after the public HTTPS constructor has validated its inputs.
    async fn read_fixture(status: u16, body: Vec<u8>) -> Result<Secret, ProviderError> {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let serve = async {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut line = String::new();
            loop {
                line.clear();
                if reader.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let headers = format!(
                "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(headers.as_bytes()).await.unwrap();
            let _ = socket.write_all(&body).await;
        };
        let mut source = OnePasswordConnectSecret::new(
            "https://fixture.invalid",
            Secret::new("fixture-token".into()),
            VAULT,
            ITEM,
            "chosen",
        )
        .unwrap();
        assert_eq!(
            format!("{source:?}"),
            "OnePasswordConnectSecret(<redacted>)"
        );
        source.client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        source.request = source
            .client
            .get(format!("http://{addr}/"))
            .build()
            .unwrap();
        let mut read = source.read();
        // An early refusal cancels the server even if it still has response bytes to send.
        tokio::select! {
            result = &mut read => result,
            () = serve => read.await,
        }
    }

    fn item(vault: &str, item: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "id":item, "vault":{"id":vault}, "fields":[
                {"id":"decoy","value":"other"}, {"id":"chosen","value":"fixture-value"}
            ]
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn connect_requires_ok_and_both_item_identifiers() {
        for (status, vault, id, expected) in [
            (200, VAULT, ITEM, Ok("fixture-value")),
            (201, VAULT, ITEM, Err(ProviderError::Unavailable)),
            (200, ITEM, ITEM, Err(ProviderError::InvalidValue)),
            (200, VAULT, VAULT, Err(ProviderError::InvalidValue)),
        ] {
            let result = read_fixture(status, item(vault, id)).await;
            assert_eq!(
                result.as_ref().map(Secret::expose).map_err(|e| *e),
                expected
            );
        }
    }

    #[tokio::test]
    async fn connect_accepts_eight_mib_and_refuses_one_more_byte() {
        for size in [8_388_608, 8_388_609] {
            let mut body = item(VAULT, ITEM);
            body.resize(size, b' ');
            let result = read_fixture(200, body).await;
            if size == 8_388_608 {
                assert_eq!(result.unwrap().expose(), "fixture-value");
            } else {
                assert_eq!(result.unwrap_err(), ProviderError::InvalidValue);
            }
        }
    }

    #[test]
    fn reject_insecure_or_ambiguous_configuration() {
        let id = "a".repeat(26);
        for origin in [
            "http://example.com",
            "http://127.0.0.1:8080",
            "https://user@example.com",
            "https://example.com/path",
            "https://example.com/?query",
            "https://example.com/#fragment",
            "file:///tmp/fixture",
        ] {
            assert!(matches!(
                OnePasswordConnectSecret::new(
                    origin,
                    Secret::new("fixture".into()),
                    &id,
                    &id,
                    "password"
                ),
                Err(ProviderError::InvalidValue)
            ));
        }
        assert!(
            OnePasswordConnectSecret::new(
                "https://example.com",
                Secret::new("fixture".into()),
                &id,
                "../items",
                "password"
            )
            .is_err()
        );
    }
}
