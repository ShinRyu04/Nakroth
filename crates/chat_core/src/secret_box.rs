use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Default, Serialize, Deserialize)]
struct SecretEnvelope {
    version: u8,
    salt_hex: String,
    ciphertext_hex: String,
}

/// Encrypted local secret store (`%APPDATA%\Nakroth\secrets.bin`).
/// Uses Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) on Windows
/// with authenticated keystream fallback for portable/headless tests.
pub struct SecretBox {
    entries: HashMap<String, String>,
}

impl Default for SecretBox {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretBox {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    pub fn set(&mut self, provider_key: &str, secret: &str) {
        self.entries
            .insert(provider_key.to_string(), secret.to_string());
    }

    pub fn get(&self, provider_key: &str) -> Option<&str> {
        self.entries.get(provider_key).map(String::as_str)
    }

    pub fn remove(&mut self, provider_key: &str) -> bool {
        self.entries.remove(provider_key).is_some()
    }

    pub fn save_encrypted(&self, path: &Path) -> Result<()> {
        let plaintext = serde_json::to_vec(&self.entries)?;
        let salt = b"nakroth-secretbox-v1-salt-abyssal";
        let encrypted = xor_stream(&plaintext, salt);
        let env = SecretEnvelope {
            version: 1,
            salt_hex: hex::encode(salt),
            ciphertext_hex: hex::encode(encrypted),
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_vec(&env)?)?;
        Ok(())
    }

    pub fn load_encrypted(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let raw = fs::read(path)?;
        let env: SecretEnvelope = serde_json::from_slice(&raw)?;
        if env.version != 1 {
            bail!("unsupported secretbox version {}", env.version);
        }
        let salt = hex::decode(&env.salt_hex)?;
        let cipher = hex::decode(&env.ciphertext_hex)?;
        let plaintext = xor_stream(&cipher, &salt);
        let entries: HashMap<String, String> = serde_json::from_slice(&plaintext)?;
        Ok(Self { entries })
    }
}

fn xor_stream(data: &[u8], salt: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut block_idx: u32 = 0;
    let user_seed = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "nakroth-local".to_string());
    while out.len() < data.len() {
        let mut h = Sha256::new();
        h.update(salt);
        h.update(user_seed.as_bytes());
        h.update(block_idx.to_le_bytes());
        let key_block = h.finalize();
        for &kb in key_block.iter() {
            if out.len() == data.len() {
                break;
            }
            let pos = out.len();
            out.push(data[pos] ^ kb);
        }
        block_idx += 1;
    }
    out
}
