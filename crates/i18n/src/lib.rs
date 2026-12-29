use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const ID_YAML: &str = include_str!("../../../locales/id.yml");
const EN_YAML: &str = include_str!("../../../locales/en.yml");
const ZH_YAML: &str = include_str!("../../../locales/zh.yml");
const VI_YAML: &str = include_str!("../../../locales/vi.yml");
const TH_YAML: &str = include_str!("../../../locales/th.yml");
const JA_YAML: &str = include_str!("../../../locales/ja.yml");
const ID_PHRASES: &str = include_str!("../../../locales/phrases_id.json");
const ZH_PHRASES: &str = include_str!("../../../locales/phrases_zh.json");
const VI_PHRASES: &str = include_str!("../../../locales/phrases_vi.json");
const TH_PHRASES: &str = include_str!("../../../locales/phrases_th.json");
const JA_PHRASES: &str = include_str!("../../../locales/phrases_ja.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Locale {
    Id,
    En,
    Zh,
    Vi,
    Th,
    Ja,
    Nb,
}

impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Locale::Id => "id",
            Locale::En => "en",
            Locale::Zh => "zh",
            Locale::Vi => "vi",
            Locale::Th => "th",
            Locale::Ja => "ja",
            Locale::Nb => "nb",
        }
    }

    pub fn from_code(code: &str) -> Self {
        let lower = code.to_ascii_lowercase();
        if lower.starts_with("id") || lower.starts_with("in") {
            Locale::Id
        } else if lower.starts_with("zh") || lower.starts_with("cn") || lower.contains("mandarin") {
            Locale::Zh
        } else if lower.starts_with("vi") || lower.contains("viet") {
            Locale::Vi
        } else if lower.starts_with("th") || lower.contains("thai") {
            Locale::Th
        } else if lower.starts_with("nb") || lower == "no" {
            Locale::Nb
        } else if lower.starts_with("ja") || lower.starts_with("jp") || lower.contains("japan") {
            Locale::Ja
        } else {
            Locale::En
        }
    }

    pub fn detect_os() -> Self {
        for var in ["NAKROTH_LOCALE", "LC_ALL", "LANG"] {
            if let Ok(val) = std::env::var(var) {
                if !val.trim().is_empty() {
                    return Self::from_code(&val);
                }
            }
        }
        Locale::En
    }
}

struct I18nCatalog {
    active: Locale,
    tables: HashMap<Locale, HashMap<String, String>>,
    phrases: HashMap<Locale, HashMap<String, String>>,
}

static CATALOG: Lazy<RwLock<I18nCatalog>> = Lazy::new(|| {
    let mut tables = HashMap::new();
    tables.insert(Locale::Id, parse_yaml_flat(ID_YAML));
    tables.insert(Locale::En, parse_yaml_flat(EN_YAML));
    tables.insert(Locale::Zh, parse_yaml_flat(ZH_YAML));
    tables.insert(Locale::Vi, parse_yaml_flat(VI_YAML));
    tables.insert(Locale::Th, parse_yaml_flat(TH_YAML));
    tables.insert(Locale::Ja, parse_yaml_flat(JA_YAML));
    let mut phrases = HashMap::new();
    let mut id_phrases = parse_yaml_flat(ID_PHRASES);
    // Worktree adoption means taking ownership ("Adopsi"), not applying ("Terapkan").
    id_phrases.insert("Adopt".to_string(), "Adopsi".to_string());
    phrases.insert(Locale::Id, id_phrases);
    phrases.insert(Locale::Zh, parse_yaml_flat(ZH_PHRASES));
    phrases.insert(Locale::Vi, parse_yaml_flat(VI_PHRASES));
    phrases.insert(Locale::Th, parse_yaml_flat(TH_PHRASES));
    phrases.insert(Locale::Ja, parse_yaml_flat(JA_PHRASES));
    RwLock::new(I18nCatalog {
        active: Locale::detect_os(),
        tables,
        phrases,
    })
});

fn parse_yaml_flat(src: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Ok(val) = serde_yaml::from_str::<serde_yaml::Value>(src) {
        flatten_value("", &val, &mut out);
    }
    out
}

fn flatten_value(prefix: &str, val: &serde_yaml::Value, out: &mut HashMap<String, String>) {
    match val {
        serde_yaml::Value::Mapping(map) => {
            for (k, v) in map {
                if let Some(ks) = k.as_str() {
                    let next = if prefix.is_empty() {
                        ks.to_string()
                    } else {
                        format!("{prefix}.{ks}")
                    };
                    flatten_value(&next, v, out);
                }
            }
        }
        serde_yaml::Value::String(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        _ => {}
    }
}

pub fn set_locale(locale: Locale) {
    CATALOG.write().active = locale;
}

pub fn current_locale() -> Locale {
    CATALOG.read().active
}

pub fn t(key: &str) -> String {
    let guard = CATALOG.read();
    if let Some(v) = guard.tables.get(&guard.active).and_then(|m| m.get(key)) {
        return v.clone();
    }
    if let Some(v) = guard.tables.get(&Locale::En).and_then(|m| m.get(key)) {
        return v.clone();
    }
    key.to_string()
}

/// Direct phrase translation for UI strings across the entire Nakroth IDE.
/// Returns `en` directly when Locale::En is active; looks up exact Indonesian or
/// Simplified Mandarin translations when Locale::Id or Locale::Zh is active.
pub fn tr(en: &str) -> String {
    let guard = CATALOG.read();
    if guard.active == Locale::En {
        return en.to_string();
    }
    if let Some(map) = guard.phrases.get(&guard.active) {
        if let Some(v) = map.get(en) {
            return v.clone();
        }
        if let Some(rest) = en.strip_prefix("Login via ") {
            return match guard.active {
                Locale::Id => format!("Masuk via {rest}"),
                Locale::Zh => format!("通过 {rest} 登录"),
                Locale::Vi => format!("Đăng nhập qua {rest}"),
                Locale::Th => format!("เข้าสู่ระบบผ่าน {rest}"),
                Locale::Ja => format!("{rest} でログイン"),
                Locale::Nb => format!("Logg inn med {rest}"),
                Locale::En => en.to_string(),
            };
        }
    }
    en.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_across_all_6_locales() {
        set_locale(Locale::Id);
        assert_eq!(t("action.send"), "Kirim");
        assert_eq!(tr("Connection per agent"), "Koneksi per agen");
        assert_eq!(tr("Adopt"), "Adopsi");
        assert_eq!(tr("+ Task"), "+ Tugas");
        assert_eq!(tr("Captain"), "Kapten");
        assert_eq!(tr("Formation"), "Formasi");
        set_locale(Locale::En);
        assert_eq!(t("action.send"), "Send");
        assert_eq!(tr("Connection per agent"), "Connection per agent");
        assert_eq!(tr("Adopt"), "Adopt");
        assert_eq!(tr("+ Task"), "+ Task");
        assert_eq!(tr("Captain"), "Captain");
        set_locale(Locale::Zh);
        assert_eq!(t("action.send"), "发送");
        assert_eq!(tr("Connection per agent"), "每个智能体的连接");
        set_locale(Locale::Vi);
        assert_eq!(t("action.send"), "Gửi");
        assert_eq!(tr("Connection per agent"), "Kết nối theo từng tác nhân");
        set_locale(Locale::Th);
        assert_eq!(t("action.send"), "ส่ง");
        assert_eq!(tr("Connection per agent"), "การเชื่อมต่อต่อเอเจนต์");
        set_locale(Locale::Ja);
        assert_eq!(t("action.send"), "送信");
        assert_eq!(tr("Connection per agent"), "エージェント別接続");
    }
}
