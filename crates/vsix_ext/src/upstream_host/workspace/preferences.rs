use super::*;

fn load_map(path: &Path) -> Result<Map<String, Value>> {
    match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e.into()),
        Ok(data) => Ok(serde_json::from_slice(&data)?),
    }
}

impl Services {
    fn preferences_path(&self, global: bool) -> PathBuf {
        if global {
            self.scope.state.join("user-settings.json")
        } else {
            self.scope
                .state
                .join(&self.scope.project)
                .join("workspace-settings.json")
        }
    }

    pub(super) fn preference_model(&self, mut project: Map<String, Value>) -> (Value, Value) {
        // Keep writes in the host profile, preserving comments and formatting in project JSONC.
        project.extend(load_map(&self.preferences_path(false)).unwrap_or_default());
        (
            model(load_map(&self.preferences_path(true)).unwrap_or_default()),
            model(project),
        )
    }

    pub(in super::super) fn change_preference(
        &self,
        target: &Value,
        key: &str,
        value: Option<&Value>,
    ) -> Result<()> {
        ensure!(
            !key.is_empty()
                && key.len() <= 512
                && !key.starts_with('[')
                && key.split('.').count() <= 64,
            "Invalid setting name"
        );
        let global = match target.as_u64() {
            Some(2) => true,
            Some(5 | 6) => false,
            None if target.is_null() => false,
            _ => anyhow::bail!("Unsupported setting target"),
        };
        let path = self.preferences_path(global);
        let mut map = load_map(&path)?;
        if let Some(value) = value {
            map.insert(key.into(), value.clone());
        } else {
            map.remove(key);
        }
        let dir = path
            .parent()
            .ok_or_else(|| anyhow!("Invalid settings location"))?;
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut tmp, &map)?;
        tmp.persist(path)?;
        Ok(())
    }

    #[cfg(windows)]
    pub(in super::super) fn secret(
        &self,
        method: &str,
        id: &str,
        key: &str,
        value: &Value,
    ) -> Result<Reply> {
        ensure!(
            self.scope.extensions.contains(&id.to_ascii_lowercase()),
            "Unknown extension"
        );
        let result = extension_secret(&self.scope.state, method, id, key, value)?;
        Ok(if result.is_null() { Reply::Empty } else { Reply::Json(result) })
    }
}

#[cfg(windows)]
pub(crate) fn extension_secret(state: &Path, method: &str, id: &str, key: &str, value: &Value) -> Result<Value> {
    use chat_core::SecretBox;
    let root = state.join("extension-secrets");
    let file = root.join(format!(
        "{:x}.bin",
        Sha256::digest(id.to_ascii_lowercase().as_bytes())
    ));
    let mut secrets = SecretBox::load_encrypted(&file)?;
    let mut keys: std::collections::BTreeSet<String> = secrets
        .get("keys")
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    let slot = format!("value:{key}");
    match method {
        "$getKeys" => return Ok(json!(keys)),
        "$getPassword" => {
            return Ok(secrets
                .get(&slot)
                .map_or(Value::Null, |v| json!(v)))
        }
        "$setPassword" => {
            secrets.set(
                &slot,
                value.as_str().ok_or_else(|| anyhow!("Invalid secret"))?,
            );
            keys.insert(key.into());
        }
        "$deletePassword" => {
            secrets.remove(&slot);
            keys.remove(key);
        }
        _ => anyhow::bail!("Unsupported secret operation"),
    }
    secrets.set("keys", &serde_json::to_string(&keys)?);
    fs::create_dir_all(&root)?;
    let tmp = tempfile::NamedTempFile::new_in(&root)?;
    secrets.save_encrypted(tmp.path())?;
    tmp.persist(file)?;
    Ok(Value::Null)
}
