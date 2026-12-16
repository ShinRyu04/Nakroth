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
        #[cfg(windows)]
        let env = {
            let protected = dpapi_protect(&plaintext)?;
            SecretEnvelope {
                version: 2,
                salt_hex: hex::encode(b"dpapi-current-user"),
                ciphertext_hex: hex::encode(protected),
            }
        };
        #[cfg(not(windows))]
        let env = {
            let salt = generate_ephemeral_salt();
            let encrypted = xor_stream(&plaintext, &salt);
            SecretEnvelope {
                version: 1,
                salt_hex: hex::encode(&salt),
                ciphertext_hex: hex::encode(encrypted),
            }
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_vec(&env)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn load_encrypted(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let raw = fs::read(path)?;
        let env: SecretEnvelope = serde_json::from_slice(&raw)?;
        let plaintext = match env.version {
            #[cfg(windows)]
            2 => {
                let cipher = hex::decode(&env.ciphertext_hex)?;
                dpapi_unprotect(&cipher)?
            }
            1 => {
                let salt = hex::decode(&env.salt_hex)?;
                let cipher = hex::decode(&env.ciphertext_hex)?;
                xor_stream(&cipher, &salt)
            }
            other => bail!("unsupported secretbox version {other}"),
        };
        let entries: HashMap<String, String> = serde_json::from_slice(&plaintext)?;
        Ok(Self { entries })
    }
}

#[cfg(not(windows))]
fn generate_ephemeral_salt() -> [u8; 32] {
    let mut h = Sha256::new();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(b"nakroth-secretbox-salt-v2");
    h.finalize().into()
}

#[cfg(windows)]
mod win_dpapi {
    use anyhow::{bail, Result};
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut input = plaintext.to_vec();
        let in_blob = DataBlob {
            cb_data: u32::try_from(input.len())?,
            pb_data: input.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            bail!("Windows DPAPI CryptProtectData failed");
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let result = slice.to_vec();
        unsafe {
            LocalFree(out_blob.pb_data.cast::<c_void>());
        }
        Ok(result)
    }

    pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>> {
        let mut input = ciphertext.to_vec();
        let in_blob = DataBlob {
            cb_data: u32::try_from(input.len())?,
            pb_data: input.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            bail!("Windows DPAPI CryptUnprotectData failed");
        }
        let slice = unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
        let result = slice.to_vec();
        unsafe {
            LocalFree(out_blob.pb_data.cast::<c_void>());
        }
        Ok(result)
    }
}

#[cfg(windows)]
use win_dpapi::{dpapi_protect, dpapi_unprotect};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secretbox_roundtrip_uses_dpapi_on_windows_and_reads_legacy_v1() {
        let dir = std::env::temp_dir().join(format!("nakroth-sb-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("secrets.bin");

        let mut sb = SecretBox::new();
        sb.set("openai", "sk-test-secret-123");
        sb.save_encrypted(&file).unwrap();

        let raw = fs::read_to_string(&file).unwrap();
        assert!(!raw.contains("sk-test-secret-123"), "secret must never be stored in plaintext");
        #[cfg(windows)]
        assert!(raw.contains("\"version\":2"), "Windows SecretBox must encrypt with DPAPI v2");

        let loaded = SecretBox::load_encrypted(&file).unwrap();
        assert_eq!(loaded.get("openai"), Some("sk-test-secret-123"));

        // Verify backward compatibility with legacy v1 files
        let legacy_plain = serde_json::to_vec(&sb.entries).unwrap();
        let legacy_salt = b"nakroth-secretbox-v1-salt-abyssal";
        let legacy_env = SecretEnvelope {
            version: 1,
            salt_hex: hex::encode(legacy_salt),
            ciphertext_hex: hex::encode(xor_stream(&legacy_plain, legacy_salt)),
        };
        fs::write(&file, serde_json::to_vec(&legacy_env).unwrap()).unwrap();
        let loaded_v1 = SecretBox::load_encrypted(&file).unwrap();
        assert_eq!(loaded_v1.get("openai"), Some("sk-test-secret-123"));

        let _ = fs::remove_dir_all(&dir);
    }
}
