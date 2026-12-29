use super::*;
use std::{cell::RefCell, collections::BTreeMap, path::Path};

#[derive(Default)]
pub(super) struct FileDecorations {
    providers: BTreeMap<u64, Provider>,
    requested: RefCell<HashSet<PathBuf>>,
    sequence: u64,
}

#[derive(Default)]
struct Provider {
    cache: HashMap<PathBuf, Option<Badge>>,
    pending: Option<(u64, Instant, Vec<PathBuf>)>,
}

pub(crate) struct Badge {
    pub(crate) text: String,
    pub(crate) tooltip: String,
    pub(crate) color: String,
    propagate: bool,
}

impl Badge {
    fn parse(data: &Value) -> Option<Self> {
        if !data.is_array() { return None; }
        let clean = |value: &Value, limit: usize| -> String {
            value.as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(limit).collect()
        };
        let text = clean(&data[2], 2);
        let tooltip = clean(&data[1], 512);
        let color = clean(&data[3]["id"], 128);
        if text.is_empty() && tooltip.is_empty() && color.is_empty() { return None; }
        Some(Self { text, tooltip, color, propagate: data[0] == true })
    }
}

impl Workspace {
    pub(crate) fn file_decoration(&self, path: &Path, folder: bool) -> Option<&Badge> {
        let state = &self.extension_ui.file_decorations;
        if state.providers.is_empty() { return None; }
        let mut result = None;
        let mut inherited = None;
        for provider in state.providers.values() {
            match provider.cache.get(path) {
                None => {
                    let mut requested = state.requested.borrow_mut();
                    if requested.len() < 256 { requested.insert(path.to_owned()); }
                }
                Some(Some(badge)) => result = Some(badge),
                Some(None) => {}
            }
            if folder && result.is_none() {
                inherited = inherited.or_else(|| provider.cache.iter().find_map(|(child, decoration)| {
                    let badge = decoration.as_ref()?;
                    (badge.propagate && child != path && child.starts_with(path)).then_some(badge)
                }));
            }
        }
        result.or(inherited)
    }

    pub(crate) fn sync_file_decorations(&mut self) {
        let Some(host) = &self.node_ext_host else { return };
        let state = &mut self.extension_ui.file_decorations;
        if state.providers.is_empty() { return; }
        let mut requested = std::mem::take(state.requested.get_mut());
        let mut retry = false;
        for (&handle, provider) in &mut state.providers {
            if let Some((_, started, paths)) = &provider.pending {
                if started.elapsed() < Duration::from_secs(10) {
                    retry = true;
                    continue;
                }
                requested.extend(paths.iter().cloned());
                provider.pending = None;
            }
            let files: Vec<_> = requested.iter().filter(|p| !provider.cache.contains_key(*p))
                .take(128).cloned().collect();
            if files.is_empty() { continue; }
            state.sequence = state.sequence.wrapping_add(1);
            host.request_file_decorations(handle, state.sequence, &files);
            provider.pending = Some((state.sequence, Instant::now(), files));
            retry |= requested.len() > 128;
        }
        if retry { *state.requested.get_mut() = requested; }
    }

    pub(crate) fn receive_file_decorations(&mut self, handle: u64, action: &str, sequence: u64, data: &Value) {
        let state = &mut self.extension_ui.file_decorations;
        match action {
            "register" if state.providers.len() < 128 => { state.providers.insert(handle, Provider::default()); }
            "remove" => { state.providers.remove(&handle); }
            "invalidate" => {
                let Some(provider) = state.providers.get_mut(&handle) else { return };
                provider.pending = None;
                if let Some(paths) = data.as_array().filter(|p| !p.is_empty() && p.len() <= 2048) {
                    for file in paths.iter().filter_map(Value::as_str) {
                        provider.cache.remove(Path::new(file));
                    }
                } else { provider.cache.clear(); }
            }
            "result" => {
                let Some(provider) = state.providers.get_mut(&handle) else { return };
                if !provider.pending.as_ref().is_some_and(|(id, _, _)| *id == sequence) { return; }
                let Some((_, _, files)) = provider.pending.take() else { return };
                if provider.cache.len() + files.len() > 2048 { provider.cache.clear(); }
                for (i, path) in files.into_iter().enumerate() {
                    let badge = data.get(i.to_string()).and_then(Badge::parse);
                    provider.cache.insert(path, badge);
                }
            }
            _ => {}
        }
    }
}
