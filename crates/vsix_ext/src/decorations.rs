use serde_json::Value;
use std::collections::BTreeMap;
use std::ops::Range;

const MAX_TYPES: usize = 1024;
const MAX_RANGES: usize = 16_384;

#[derive(Clone, Debug)]
pub struct Decoration {
    /// Zero-based row and UTF-16 column, with an exclusive end.
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub options: Value,
}

#[derive(Clone, Debug)]
pub enum DecorationChange {
    Register(String, Value),
    Set(String, String, Vec<Decoration>),
    Remove(String),
    Close(String),
}

// Only bounded image payloads and plain text reach the renderer.
fn style(input: &Value, depth: u8) -> Value {
    let Some(fields) = input.as_object() else {
        return Value::Null;
    };
    let mut result = serde_json::Map::new();
    for (key, value) in fields {
        let property = match key.as_str() {
            "light" | "dark" if depth == 0 => style(value, 1),
            "before" | "after" if depth < 2 => style(value, 2),
            "isWholeLine" if value.is_boolean() => value.clone(),
            "contentIconPath" | "gutterIconPath" => {
                let Some(path) = icon_location(value) else {
                    continue;
                };
                Value::String(path)
            }
            "overviewRulerLane" if value.as_u64().is_some_and(|lane| (1..=7).contains(&lane)) => value.clone(),
            "outline" | "borderRadius" | "margin" | "borderWidth" | "outlineWidth"
            | "width" | "height"
                if value.is_string() && value.as_str().is_some_and(|s| s.len() <= 128) =>
            {
                value.clone()
            }
            "color" | "backgroundColor" | "borderColor" | "border" | "textDecoration"
            | "overviewRulerColor" | "outlineColor"
            | "fontWeight" | "fontStyle" | "opacity" | "contentText" => {
                let Some(text) = value.as_str().or_else(|| value["id"].as_str()) else {
                    continue;
                };
                if text.len() > 512 {
                    continue;
                }
                Value::String(text.to_owned())
            }
            _ => continue,
        };
        if !property.is_null() {
            result.insert(key.clone(), property);
        }
    }
    if result.is_empty() {
        Value::Null
    } else {
        Value::Object(result)
    }
}

fn icon_location(value: &Value) -> Option<String> {
    let raw = value
        .as_str()
        .or_else(|| value["fsPath"].as_str())
        .or_else(|| value["path"].as_str())?;
    if raw.len() > 96 * 1024 || !value["authority"].as_str().unwrap_or_default().is_empty() {
        return None;
    }
    if value["scheme"] == "data" || raw.starts_with("data:") {
        let data = raw.trim_start_matches("data:");
        if ![
            "image/png;base64,",
            "image/gif;base64,",
            "image/webp;base64,",
        ]
        .iter()
        .any(|mime| data.starts_with(mime))
        {
            return None;
        }
        return Some(format!("data:{data}"));
    }
    if value["scheme"].as_str().is_some_and(|s| s != "file") || raw.len() > 2048 {
        return None;
    }
    let path = if cfg!(windows) && raw.as_bytes().get(2) == Some(&b':') {
        raw.trim_start_matches('/')
    } else {
        raw
    };
    Some(path.to_owned())
}

pub fn icon_bytes(uri: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let (header, bytes) = uri.split_once(',')?;
    if !matches!(
        header,
        "data:image/gif;base64" | "data:image/png;base64" | "data:image/webp;base64"
    ) || bytes.len() > 96 * 1024
    {
        return None;
    }
    base64::engine::general_purpose::STANDARD.decode(bytes).ok()
}

fn decode(values: [&Value; 4], options: &Value) -> Option<Decoration> {
    let [a, b, c, d] = values.map(|v| usize::try_from(v.as_u64()?.checked_sub(1)?).ok());
    let start = (a?, b?);
    let end = (c?, d?);
    (start <= end).then(|| Decoration {
        start,
        end,
        options: style(options, 0),
    })
}

fn ranges(value: &Value, fast: bool) -> Option<Vec<Decoration>> {
    let items = value.as_array()?;
    if fast {
        return Some(
            items
                .chunks_exact(4)
                .take(MAX_RANGES)
                .filter_map(|r| decode([&r[0], &r[1], &r[2], &r[3]], &Value::Null))
                .collect(),
        );
    }
    Some(
        items
            .iter()
            .take(MAX_RANGES)
            .filter_map(|item| {
                let r = item.get("range").unwrap_or(item);
                let mut result = decode(
                    [
                        &r["startLineNumber"],
                        &r["startColumn"],
                        &r["endLineNumber"],
                        &r["endColumn"],
                    ],
                    &item["renderOptions"],
                )?;
                if let Some(hover) = item.get("hoverMessage") {
                    let text = hover
                        .as_array()
                        .map(Vec::as_slice)
                        .unwrap_or_else(|| std::slice::from_ref(hover))
                        .iter()
                        .filter_map(|v| v.as_str().or_else(|| v["value"].as_str()))
                        .take(4)
                        .map(|s| s.chars().take(512).collect::<String>())
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !text.is_empty() {
                        result.options["hoverMessage"] = Value::String(text);
                    }
                }
                Some(result)
            })
            .collect(),
    )
}

fn key(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .map(str::to_owned)
}

impl DecorationChange {
    pub(crate) fn legacy(event: &Value) -> Option<Self> {
        let path = || {
            event["path"]
                .as_str()
                .filter(|p| p.len() <= 32768)
                .map(str::to_owned)
        };
        Some(match event["action"].as_str()? {
            "register" => Self::Register(key(&event["key"])?, style(&event["options"], 0)),
            "set" => Self::Set(
                key(&event["key"])?,
                path()?,
                ranges(&event["ranges"], false)?,
            ),
            "remove" => Self::Remove(key(&event["key"])?),
            "close" => Self::Close(path()?),
            _ => return None,
        })
    }

    pub(crate) fn rpc(
        method: &str,
        args: &[Value],
        path: impl FnOnce(&str) -> Option<String>,
    ) -> Option<Self> {
        Some(match method {
            "$registerTextEditorDecorationType" => {
                let [.., id, options] = args else { return None };
                Self::Register(key(id)?, style(options, 0))
            }
            "$removeTextEditorDecorationType" => Self::Remove(key(args.first()?)?),
            "$trySetDecorations" | "$trySetDecorationsFast" => {
                let path = path(args.first()?.as_str()?)?;
                Self::Set(
                    key(args.get(1)?)?,
                    path,
                    ranges(args.get(2)?, method.ends_with("Fast"))?,
                )
            }
            _ => return None,
        })
    }
}

struct DecorationType {
    options: Value,
    files: BTreeMap<String, Vec<Decoration>>,
}

#[derive(Default)]
pub struct Decorations {
    types: BTreeMap<String, DecorationType>,
    count: usize,
}

pub fn icons(style: &Value) -> impl Iterator<Item = &str> {
    [style, &style["light"], &style["dark"]].into_iter().flat_map(|variant| {
        [&variant["gutterIconPath"], &variant["before"]["contentIconPath"], &variant["after"]["contentIconPath"]]
            .into_iter().filter_map(Value::as_str)
    })
}

impl Decorations {
    pub fn active_icons(&self) -> std::collections::HashSet<&str> {
        self.types.values().filter(|ty| !ty.files.is_empty()).flat_map(|ty| {
            icons(&ty.options).chain(ty.files.values().flatten().filter(|d| !d.options.is_null())
                .flat_map(|d| icons(&d.options)))
        }).collect()
    }
    pub fn apply(&mut self, change: DecorationChange) {
        match change {
            DecorationChange::Register(id, options) => {
                if let Some(ty) = self.types.get_mut(&id) {
                    ty.options = options;
                } else if self.types.len() < MAX_TYPES {
                    self.types.insert(
                        id,
                        DecorationType {
                            options,
                            files: BTreeMap::new(),
                        },
                    );
                }
            }
            DecorationChange::Set(id, path, mut ranges) => {
                let Some(ty) = self.types.get_mut(&id) else {
                    return;
                };
                if let Some(previous) = ty.files.remove(&path) {
                    self.count -= previous.len();
                }
                ranges.truncate(MAX_RANGES - self.count);
                if !ranges.is_empty() {
                    self.count += ranges.len();
                    ranges.sort_by_key(|item| item.start);
                    ty.files.insert(path, ranges);
                }
            }
            DecorationChange::Remove(id) => {
                if let Some(ty) = self.types.remove(&id) {
                    self.count -= ty.files.values().map(Vec::len).sum::<usize>();
                }
            }
            DecorationChange::Close(path) => {
                for ty in self.types.values_mut() {
                    if let Some(previous) = ty.files.remove(&path) {
                        self.count -= previous.len();
                    }
                }
            }
        }
    }

    pub fn overview<'a>(&'a self, path: &'a str, light: bool) -> impl Iterator<Item = (usize, usize, u8, &'a str)> + 'a {
        let theme = if light { "light" } else { "dark" };
        self.types.values().filter_map(move |ty| {
            let style = &ty.options;
            let color = style[theme]["overviewRulerColor"].as_str().or_else(|| style["overviewRulerColor"].as_str())?;
            let lane = style["overviewRulerLane"].as_u64().unwrap_or(2) as u8;
            Some((ty.files.get(path)?, color, lane))
        }).flat_map(|(marks, color, lane)| marks.iter().map(move |d| {
            let end = if d.end.1 == 0 && d.end.0 > d.start.0 { d.end.0 - 1 } else { d.end.0 };
            (d.start.0, end, lane, color)
        }))
    }

    pub fn visible<'a>(
        &'a self,
        path: &'a str,
        rows: Range<usize>,
    ) -> impl Iterator<Item = (&'a Value, &'a Decoration)> + 'a {
        self.types
            .values()
            .filter_map(move |ty| Some((&ty.options, ty.files.get(path)?)))
            .flat_map(move |(style, items)| {
                let last = items.partition_point(|d| d.start.0 < rows.end);
                items[..last]
                    .iter()
                    .filter(move |d| d.end.0 >= rows.start)
                    .map(move |d| (style, d))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn icons_and_plain_text_hover_are_bounded() {
        let uri = serde_json::json!({"scheme":"data","path":"image/gif;base64,R0lG"});
        assert_eq!(icon_bytes(&icon_location(&uri).unwrap()).unwrap(), b"GIF");
        assert!(icon_location(&json!({"scheme":"https","path":"logo.png"})).is_none());
        let value = json!([{"range":{"startLineNumber":1,"startColumn":1,"endLineNumber":1,"endColumn":2},"hoverMessage":[{"value":"note"}],"renderOptions":{"after":{"contentIconPath":uri}}}]);
        let decoded = ranges(&value, false).unwrap();
        assert_eq!(decoded[0].options["hoverMessage"], "note");
        assert!(decoded[0].options["after"]["contentIconPath"].is_string());
    }

    #[test]
    fn decoration_replacement_and_disposal_are_scoped() {
        let mut state = Decorations::default();
        let rpc = |method, args: &[Value]| {
            DecorationChange::rpc(method, args, |id| match id {
                "a" => Some("one.rs".into()),
                "b" => Some("two.rs".into()),
                _ => None,
            })
            .unwrap()
        };
        state.apply(rpc(
            "$registerTextEditorDecorationType",
            &[
                json!({"value":"fixture"}),
                json!("d"),
                json!({"backgroundColor":"red"}),
            ],
        ));
        for editor in ["a", "b"] {
            state.apply(rpc(
                "$trySetDecorationsFast",
                &[
                    json!(editor),
                    json!("d"),
                    json!([1, 3, 1, 5, 0, 1, 2, 1, 2, 1, 1, 1]),
                ],
            ));
        }
        let (style, range) = state.visible("one.rs", 0..1).next().unwrap();
        assert_eq!(style["backgroundColor"], "red");
        assert_eq!((range.start, range.end), ((0, 2), (0, 4)));
        assert_eq!(state.visible("one.rs", 0..2).count(), 1);
        state.apply(rpc(
            "$trySetDecorations",
            &[
                json!("a"),
                json!("d"),
                json!([{
                    "range":{"startLineNumber":2,"startColumn":1,"endLineNumber":2,"endColumn":1},
                    "renderOptions":{"after":{"contentText":"note"}}
                }]),
            ],
        ));
        assert_eq!(state.visible("one.rs", 0..1).count(), 0);
        assert_eq!(
            state.visible("one.rs", 1..2).next().unwrap().1.options["after"]["contentText"],
            "note"
        );
        state.apply(rpc(
            "$trySetDecorationsFast",
            &[json!("a"), json!("d"), json!([])],
        ));
        assert_eq!(state.visible("one.rs", 0..2).count(), 0);
        assert_eq!(state.visible("two.rs", 0..2).count(), 1);
        state.apply(rpc("$removeTextEditorDecorationType", &[json!("d")]));
        assert_eq!(state.visible("two.rs", 0..2).count(), 0);
    }
}
