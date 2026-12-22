//! At-rest protection for credentials embedded in provider configuration.
//!
//! Direct-URL providers may carry HTTP headers such as `Authorization` tokens.
//! Those values are sealed with AES-256-GCM (`laflix_security::seal_secret`)
//! before the provider record is written to SQLite, and opened again when the
//! record is listed by the API, validated, resolved, or handed to mpv.
//!
//! Layout inside `ProviderRecord::config`:
//! `{ "headers": [{ "name": "Authorization", "valueSealed": "base64(nonce||ciphertext)" }] }`
//! Records written before sealing existed (with a plaintext `value`) still load.

use laflix_core::{LaflixError, ProviderRecord, Result};
use laflix_security::{open_secret, seal_secret};
use serde_json::Value;

const HEADER_AAD: &[u8] = b"laflix.provider.header.v1";

/// Seal every `headers[].value` in a provider config. Entries that already use
/// `valueSealed` are left untouched, so sealing is idempotent.
pub fn seal_provider_config(key: &[u8; 32], config: &Value) -> Result<Value> {
    let mut out = config.clone();
    let Some(headers) = out.get_mut("headers").and_then(Value::as_array_mut) else {
        return Ok(out);
    };
    for entry in headers.iter_mut() {
        let Some(obj) = entry.as_object_mut() else { continue };
        if obj.contains_key("valueSealed") {
            continue;
        }
        let Some(value) = obj.remove("value") else { continue };
        let plaintext = value.as_str().unwrap_or_default();
        let sealed = seal_secret(key, plaintext.as_bytes(), HEADER_AAD)
            .map_err(|e| LaflixError::Other(format!("could not seal provider header: {e}")))?;
        obj.insert("valueSealed".to_string(), Value::String(sealed));
    }
    Ok(out)
}

/// Open every sealed header value back into `headers[].value`. A value that
/// cannot be decrypted (for example after the key file was replaced) becomes an
/// empty string so the rest of the record still loads.
pub fn open_provider_config(key: &[u8; 32], config: &Value) -> Value {
    let mut out = config.clone();
    let Some(headers) = out.get_mut("headers").and_then(Value::as_array_mut) else {
        return out;
    };
    for entry in headers.iter_mut() {
        let Some(obj) = entry.as_object_mut() else { continue };
        let Some(sealed) = obj.remove("valueSealed") else { continue };
        let opened = sealed
            .as_str()
            .and_then(|token| open_secret(key, token, HEADER_AAD).ok())
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_else(|| {
                tracing::warn!("a stored provider header could not be decrypted and was blanked");
                String::new()
            });
        obj.insert("value".to_string(), Value::String(opened));
    }
    out
}

/// Open a provider config for a portable data-file export. Sealed header
/// values are decrypted; a header that cannot be decrypted (for example after
/// the key file was replaced) is dropped instead of being exported blank, so a
/// re-import can never overwrite a working credential with an empty value.
pub fn export_provider_config(key: &[u8; 32], config: &Value) -> Value {
    let mut out = config.clone();
    let Some(headers) = out.get_mut("headers").and_then(Value::as_array_mut) else {
        return out;
    };
    headers.retain_mut(|entry| {
        let Some(obj) = entry.as_object_mut() else { return true; };
        let Some(sealed) = obj.remove("valueSealed") else { return true; };
        let opened = sealed
            .as_str()
            .and_then(|token| open_secret(key, token, HEADER_AAD).ok())
            .and_then(|bytes| String::from_utf8(bytes).ok());
        match opened {
            Some(value) => {
                obj.insert("value".to_string(), Value::String(value));
                true
            }
            None => {
                tracing::warn!("dropping an undecryptable provider header from the data file export");
                false
            }
        }
    });
    out
}

/// Decrypt a provider record for a portable data-file export.
pub fn export_provider(key: &[u8; 32], record: &ProviderRecord) -> ProviderRecord {
    let mut out = record.clone();
    out.config = export_provider_config(key, &record.config);
    out
}

/// Decrypt a provider record loaded from SQLite for API responses, validation
/// and stream resolution.
pub fn decrypt_provider(key: &[u8; 32], record: &ProviderRecord) -> ProviderRecord {
    let mut out = record.clone();
    out.config = open_provider_config(key, &record.config);
    out
}

/// Seal a provider record's config just before persisting it.
pub fn encrypt_provider(key: &[u8; 32], record: &ProviderRecord) -> Result<ProviderRecord> {
    let mut out = record.clone();
    out.config = seal_provider_config(key, &record.config)?;
    Ok(out)
}

/// Extract decrypted HTTP headers from a provider config.
pub fn provider_headers(key: &[u8; 32], record: &ProviderRecord) -> Vec<(String, String)> {
    let config = open_provider_config(key, &record.config);
    let Some(headers) = config.get("headers").and_then(Value::as_array) else {
        return Vec::new();
    };
    headers
        .iter()
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?.trim();
            let value = entry.get("value")?.as_str()?;
            if name.is_empty() || value.is_empty() {
                None
            } else {
                Some((name.to_string(), value.to_string()))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use laflix_core::ProviderKind;
    use serde_json::json;

    fn record(config: Value) -> ProviderRecord {
        ProviderRecord {
            id: "prov_test".into(),
            kind: ProviderKind::DirectUrl,
            name: "Test".into(),
            config,
            enabled: true,
            priority: 0,
            created_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn export_drops_undecryptable_headers_and_opens_valid_ones() {
        let key = [7u8; 32];
        let config = json!({
            "headers": [
                { "name": "Authorization", "value": "Bearer secret" },
                { "name": "X-Other", "value": "keep" }
            ]
        });
        let sealed = seal_provider_config(&key, &config).unwrap();
        let exported = export_provider_config(&key, &sealed);
        assert_eq!(exported["headers"].as_array().unwrap().len(), 2);
        assert_eq!(exported["headers"][0]["value"], "Bearer secret");
        assert!(exported["headers"][0].get("valueSealed").is_none());
        // A different key cannot open the headers: they are dropped, never blank.
        let wrong = export_provider_config(&[9u8; 32], &sealed);
        assert!(wrong["headers"].as_array().unwrap().is_empty());
    }

    #[test]
    fn headers_are_sealed_and_reopened() {
        let key = [7u8; 32];
        let config = json!({
            "mode": "auto",
            "urlTemplate": null,
            "entries": [],
            "headers": [
                { "name": "Authorization", "value": "Bearer super-secret-token" },
                { "name": "X-Api-Key", "value": "k-123" },
                { "name": "X-Empty", "value": "" }
            ]
        });
        let sealed = seal_provider_config(&key, &config).unwrap();
        let sealed_text = sealed.to_string();
        assert!(!sealed_text.contains("super-secret-token"));
        assert!(!sealed_text.contains("k-123"));
        assert_eq!(sealed["headers"][0]["name"], "Authorization");
        assert!(sealed["headers"][0].get("value").is_none());
        assert!(sealed["headers"][0]["valueSealed"].as_str().unwrap().len() > 20);

        // Sealing again does not double-encrypt.
        let again = seal_provider_config(&key, &sealed).unwrap();
        assert_eq!(again, sealed);

        let opened = open_provider_config(&key, &sealed);
        assert_eq!(opened, config);

        let headers = provider_headers(&key, &record(sealed));
        assert_eq!(
            headers,
            vec![
                ("Authorization".to_string(), "Bearer super-secret-token".to_string()),
                ("X-Api-Key".to_string(), "k-123".to_string())
            ]
        );
    }

    #[test]
    fn wrong_key_blanks_value_instead_of_leaking_ciphertext() {
        let config = json!({ "headers": [{ "name": "Authorization", "value": "Bearer hidden" }] });
        let sealed = seal_provider_config(&[1u8; 32], &config).unwrap();
        let opened = open_provider_config(&[2u8; 32], &sealed);
        assert_eq!(opened["headers"][0]["value"], "");
    }

    #[test]
    fn legacy_plaintext_headers_still_load() {
        let key = [3u8; 32];
        let config = json!({ "headers": [{ "name": "X-Legacy", "value": "plain" }] });
        assert_eq!(open_provider_config(&key, &config), config);
        assert_eq!(
            provider_headers(&key, &record(config)),
            vec![("X-Legacy".to_string(), "plain".to_string())]
        );
    }
}
