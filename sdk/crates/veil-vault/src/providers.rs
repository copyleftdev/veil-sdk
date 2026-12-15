//! Read-only adapters using official clients and their configured identity and TLS settings.
use crate::{ProviderError, Secret, SecretSource};
use std::{future::Future, pin::Pin, process::Stdio, time::Duration};
use tokio::process::Command;
use zeroize::Zeroizing;

/// AWS Secrets Manager SecretString. An omitted version reads AWSCURRENT.
#[derive(Debug)]
pub struct AwsSecret {
    pub id: String,
    pub version_id: Option<String>,
}

/// OpenBao KV v2 string field. An omitted version reads the latest version.
#[derive(Debug)]
pub struct BaoSecret {
    pub mount: String,
    pub path: String,
    pub field: String,
    pub version: Option<std::num::NonZeroU64>,
}

/// HashiCorp Vault KV v2 string field, read with the configured Vault CLI identity.
/// Select a positive revision to pin the value, or omit it to follow rotation.
#[derive(Debug)]
pub struct VaultKv2Secret {
    pub mount: String,
    pub path: String,
    pub field: String,
    pub version: Option<std::num::NonZeroU64>,
}

async fn read_json(mut cmd: Command) -> Result<serde_json::Value, ProviderError> {
    cmd.kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    let output = tokio::time::timeout(Duration::from_secs(30), cmd.output())
        .await
        .map_err(|_| ProviderError::Timeout)?
        .map_err(|_| ProviderError::Unavailable)?;
    let bytes = Zeroizing::new(output.stdout);
    if !output.status.success() {
        return Err(ProviderError::Unavailable);
    }
    serde_json::from_slice(&bytes).map_err(|_| ProviderError::InvalidValue)
}

fn string(value: serde_json::Value) -> Result<Secret, ProviderError> {
    match value {
        serde_json::Value::String(s) => Ok(Secret::new(s)),
        _ => Err(ProviderError::InvalidValue),
    }
}

impl SecretSource for AwsSecret {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(async {
            let mut cmd = Command::new("aws");
            cmd.env("AWS_PAGER", "")
                .env("AWS_CLI_AUTO_PROMPT", "off")
                .args(["secretsmanager", "get-secret-value"])
                .arg(format!("--secret-id={}", self.id))
                .args(["--query", "SecretString", "--output", "json"]);
            if let Some(version) = &self.version_id {
                cmd.arg(format!("--version-id={version}"));
            }
            string(read_json(cmd).await?)
        })
    }
}

async fn read_kv2(
    client: &str,
    mount: &str,
    path: &str,
    field: &str,
    version: Option<std::num::NonZeroU64>,
) -> Result<Secret, ProviderError> {
    let mut cmd = Command::new(client);
    cmd.args(["kv", "get", "-format=json"])
        .arg(format!("-mount={mount}"));
    if let Some(version) = version {
        cmd.arg(format!("-version={version}"));
    }
    cmd.arg("--").arg(path);
    let mut response = read_json(cmd).await?;
    let value = response
        .pointer_mut("/data/data")
        .and_then(|record| record.get_mut(field))
        .ok_or(ProviderError::InvalidValue)?;
    string(value.take())
}

impl SecretSource for BaoSecret {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(read_kv2(
            "bao",
            &self.mount,
            &self.path,
            &self.field,
            self.version,
        ))
    }
}

impl SecretSource for VaultKv2Secret {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        Box::pin(read_kv2(
            "vault",
            &self.mount,
            &self.path,
            &self.field,
            self.version,
        ))
    }
}

/// Read a UTF-8 value from Google Secret Manager. None selects the latest version.
#[derive(Debug)]
pub struct GcpSecret {
    pub project: String,
    pub id: String,
    pub version: Option<std::num::NonZeroU64>,
    pub location: Option<String>,
}

impl SecretSource for GcpSecret {
    fn read(&self) -> Pin<Box<dyn Future<Output = Result<Secret, ProviderError>> + Send + '_>> {
        use base64::{
            Engine,
            engine::general_purpose::{STANDARD, URL_SAFE},
        };
        Box::pin(async {
            let mut cmd = Command::new("gcloud");
            cmd.args(["secrets", "versions", "access"])
                .arg(
                    self.version
                        .map_or_else(|| "latest".into(), |v| v.to_string()),
                )
                .arg(format!("--project={}", self.project))
                .arg(format!("--secret={}", self.id))
                .args(["--quiet", "--format=json(payload.data)"]);
            if let Some(region) = &self.location {
                cmd.arg(format!("--location={region}"));
            }
            let mut response = read_json(cmd).await?;
            let encoded = response
                .pointer_mut("/payload/data")
                .ok_or(ProviderError::InvalidValue)?
                .take();
            let serde_json::Value::String(encoded) = encoded else {
                return Err(ProviderError::InvalidValue);
            };
            let encoded = Zeroizing::new(encoded);
            let bytes = URL_SAFE
                .decode(encoded.as_bytes())
                .or_else(|_| STANDARD.decode(encoded.as_bytes()))
                .map_err(|_| ProviderError::InvalidValue)?;
            String::from_utf8(bytes).map(Secret::new).map_err(|error| {
                drop(Zeroizing::new(error.into_bytes()));
                ProviderError::InvalidValue
            })
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cli_output_requires_success_valid_json_and_a_string_secret() {
        for (script, expected) in [
            (r#"printf '%s' '"fixture"'"#, Ok("fixture")),
            (
                r#"printf '%s' '"fixture"'; exit 1"#,
                Err(ProviderError::Unavailable),
            ),
            ("printf invalid", Err(ProviderError::InvalidValue)),
            ("printf null", Err(ProviderError::InvalidValue)),
        ] {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            let value = read_json(cmd).await.and_then(string);
            assert_eq!(value.as_ref().map(Secret::expose).map_err(|e| *e), expected);
        }
    }
}
