use gpui::{div, prelude::*, px, Div, HighlightStyle, Rgba};
use serde_json::Value;
use std::{cell::RefCell, collections::BTreeMap, ops::Range, sync::Arc};
use editor_view::wrap::{Layout, ProjectedLine};
use image::metadata::LoopCount;
use std::time::Instant;

#[derive(PartialEq)]
struct LayoutKey {
    buffer: editor_core::BufferId,
    version: u64,
    path: String,
    cols: usize,
    tab: usize,
    light: bool,
    icon_cells: usize,
}
use theme_core::NakrothTheme;
use vsix_ext::decorations::Decoration;

#[derive(Default)]
pub(super) struct EffectCache {
    layouts: [RefCell<Option<(LayoutKey, Layout)>>; 2],
    pub(super) generation: u64,
    items: RefCell<std::collections::HashMap<String, Option<Arc<Icon>>>>,
}

struct Icon {
    image: Arc<gpui::RenderImage>,
    bytes: usize,
    loops: LoopCount,
    started: std::sync::OnceLock<Instant>,
    ends: Vec<u64>,
}

impl Icon {
    fn frame(&self, elapsed_ms: u64) -> (usize, bool) {
        if self.ends.len() <= 1 { return (0, false); }
        let period = self.ends[self.ends.len() - 1];
        if matches!(self.loops, LoopCount::Finite(n) if elapsed_ms / period >= u64::from(n.get())) {
            return (self.ends.len() - 1, false);
        }
        (self.ends.partition_point(|&end| end <= elapsed_ms % period), true)
    }
}

fn webp_animation_background(bytes: &[u8]) -> Option<[u8; 4]> {
    let mut offset = 12usize;
    while offset.checked_add(8)? <= bytes.len() {
        let size = u32::from_le_bytes(bytes.get(offset + 4..offset + 8)?.try_into().ok()?) as usize;
        if &bytes[offset..offset + 4] == b"ANIM" && size >= 4 {
            let data = bytes.get(offset + 8..offset + 12)?;
            return Some([data[2], data[1], data[0], data[3]]);
        }
        offset = offset.checked_add(8 + size + (size & 1))?;
    }
    None
}

fn decode_icon(bytes: &[u8]) -> Option<Icon> {
    use image::{AnimationDecoder, Frame, ImageFormat, ImageReader};
    use std::io::Cursor;
    let format = image::guess_format(bytes).ok()?;
    let (w, h) = ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .ok()?;
    if w == 0 || h == 0 || w > 512 || h > 512 {
        return None;
    }
    let mut loops = LoopCount::Infinite;
    let animation = match format {
        ImageFormat::Gif => {
            let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?;
            loops = decoder.loop_count();
            Some(decoder.into_frames())
        }
        ImageFormat::WebP => {
            let mut decoder = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
            loops = decoder.loop_count();
            let animated = decoder.has_animation();
            if animated {
                decoder.set_background_color(image::Rgba(
                    webp_animation_background(bytes).unwrap_or([0, 0, 0, 0]),
                )).ok()?;
            }
            animated.then(|| decoder.into_frames())
        }
        ImageFormat::Png => {
            let decoder = image::codecs::png::PngDecoder::new(Cursor::new(bytes)).ok()?;
            if decoder.is_apng().ok()? {
                let apng = decoder.apng().ok()?;
                loops = apng.loop_count();
                Some(apng.into_frames())
            } else { None }
        }
        ImageFormat::Jpeg => None,
        _ => return None,
    };
    let frames = if let Some(animation) = animation {
        let area = w as usize * h as usize;
        let edge = w.max(h).max(64);
        let scaled = ((w * 64 / edge).max(1), (h * 64 / edge).max(1));
        let capacity = 64;
        let input_limit = (8_388_608 / area).clamp(1, 512);
        let mut sampled: Vec<(image::RgbaImage, u32)> = Vec::with_capacity(capacity);
        let mut stride = 1;
        for (index, frame) in animation.take(input_limit).enumerate() {
            let frame = frame.ok()?;
            if frame.buffer().dimensions() != (w, h) { return None; }
            let delay = std::time::Duration::from(frame.delay()).as_millis().clamp(10, 60_000) as u32;
            if sampled.len() == capacity && capacity > 1 && index % stride == 0 {
                let mut merged: Vec<(image::RgbaImage, u32)> = Vec::with_capacity(capacity);
                for (i, (image, ms)) in sampled.drain(..).enumerate() {
                    if i % 2 == 0 { merged.push((image, ms)); }
                    else if let Some(last) = merged.last_mut() { last.1 += ms; }
                }
                sampled = merged;
                stride *= 2;
            }
            if index % stride == 0 && sampled.len() < capacity {
                let pixels = if (w, h) == scaled { frame.into_buffer() } else {
                    image::imageops::resize(frame.buffer(), scaled.0, scaled.1, image::imageops::FilterType::Triangle)
                };
                sampled.push((pixels, delay));
            } else if let Some(last) = sampled.last_mut() { last.1 += delay; }
        }
        sampled.into_iter().map(|(pixels, ms)| Frame::from_parts(pixels, 0, 0,
            image::Delay::from_numer_denom_ms(ms, 1))).collect::<Vec<_>>()
    } else {
        vec![Frame::new(image::load_from_memory_with_format(bytes, format).ok()?.into_rgba8())]
    };
    if frames.is_empty() {
        return None;
    }
    let bytes = frames.iter().map(|f| f.buffer().as_raw().len()).sum();
    let mut total = 0;
    let ends = frames.iter().map(|frame| {
        total += std::time::Duration::from(frame.delay()).as_millis().max(1) as u64;
        total
    }).collect();
    let frames: Vec<_> = frames
        .into_iter()
        .map(|frame| {
            let delay = frame.delay();
            let mut pixels = frame.into_buffer();
            for pixel in pixels.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            Frame::from_parts(pixels, 0, 0, delay)
        })
        .collect();
    Some(Icon { image: Arc::new(gpui::RenderImage::new(frames)), bytes, loops, ends, started: Default::default() })
}

impl EffectCache {
    pub(super) fn invalidate(&mut self, registered: Option<&Value>, store: Option<&vsix_ext::decorations::Decorations>,
        retired: &mut Vec<Arc<gpui::RenderImage>>) {
        self.generation = self.generation.wrapping_add(1);
        self.layouts = Default::default();
        let items = self.items.get_mut();
        if items.is_empty() { return; }
        let active = store.map(|d| d.active_icons()).unwrap_or_default();
        items.retain(|key, icon| {
            let reload = registered.is_some_and(|style| vsix_ext::decorations::icons(style).any(|k| k == key));
            if !reload && active.contains(key.as_str()) { return true; }
            if let Some(icon) = icon { retired.push(icon.image.clone()); }
            false
        });
    }

    fn load(key: &str, runtime: &vsix_ext::runtime::VsixLanguageRuntime) -> Option<Icon> {
        if key.starts_with("data:") {
            return decode_icon(&vsix_ext::decorations::icon_bytes(key)?);
        }
        let path = std::path::Path::new(key);
        if !path.is_absolute() || key.starts_with(['\\', '/']) && cfg!(windows) { return None; }
        let path = path.canonicalize().ok()?;
        if !runtime.installed_metas.iter().any(|m| !m.js_disabled && m.install_dir.canonicalize()
            .is_ok_and(|dir| path.starts_with(dir))) { return None; }
        let file = std::fs::File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() || meta.len() > 262144 { return None; }
        use std::io::Read;
        let mut data = Vec::with_capacity(meta.len() as usize);
        file.take(262145).read_to_end(&mut data).ok()?;
        if data.len() > 262144 { return None; }
        decode_icon(&data)
    }

    pub(super) fn image(&self, key: &str, runtime: &vsix_ext::runtime::VsixLanguageRuntime, size: f32) -> Option<gpui::AnyElement> {
        let mut items = self.items.borrow_mut();
        if !items.contains_key(key) {
            if items.len() >= 64 { return None; }
            let used: usize = items.values().flatten().map(|icon| icon.bytes).sum();
            let icon = Self::load(key, runtime).filter(|icon| icon.bytes + used <= 8 * 1024 * 1024);
            items.insert(key.to_owned(), icon.map(Arc::new));
        }
        let icon = items.get(key)?.as_ref()?.clone();
        Some(gpui::canvas(|_, _, _| (), move |bounds, (), window, _| {
            if !window.content_mask().bounds.intersects(&bounds) { return; }
            let elapsed = icon.started.get_or_init(Instant::now).elapsed().as_millis() as u64;
            let (index, playing) = icon.frame(elapsed);
            let bounds = gpui::ObjectFit::Contain.get_bounds(bounds, icon.image.size(index));
            if window.paint_image(bounds, Default::default(), icon.image.clone(), index, false).is_ok()
                && playing && window.is_window_active() {
                window.request_animation_frame();
            }
        }).size(px(size)).into_any_element())
    }
}

#[test]
fn animated_icon_retains_source_delays_and_rejects_corrupt_data() {
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
        for (ms, color) in [(60, [255, 0, 0, 255]), (140, [0, 0, 255, 255])] {
            let mut rgba = image::RgbaImage::new(4, 4);
            rgba.put_pixel(0, 0, image::Rgba(color));
            encoder
                .encode_frame(image::Frame::from_parts(
                    rgba,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(ms, 1),
                ))
                .unwrap();
        }
    }
    let mut icon = decode_icon(&bytes).unwrap();
    assert_eq!(icon.bytes, 128);
    assert_eq!(icon.image.frame_count(), 2);
    assert_eq!(&icon.image.as_bytes(0).unwrap()[..4], &[0, 0, 255, 255]);
    assert_eq!(icon.image.as_bytes(0).unwrap()[7], 0);
    assert_eq!(&icon.image.as_bytes(1).unwrap()[..4], &[255, 0, 0, 255]);
    assert_eq!(std::time::Duration::from(icon.image.delay(1)).as_millis(), 140);
    assert_eq!(icon.frame(59), (0, true));
    assert_eq!(icon.frame(60), (1, true));
    icon.loops = LoopCount::Infinite;
    assert_eq!(icon.frame(200), (0, true));
    icon.loops = LoopCount::Finite(std::num::NonZeroU32::new(2).unwrap());
    assert_eq!(icon.frame(400), (1, false));
    assert!(decode_icon(b"GIF89a").is_none());
    let mut oversized = Vec::new();
    image::codecs::gif::GifEncoder::new(&mut oversized)
        .encode_frame(image::Frame::new(image::RgbaImage::new(513, 1))).unwrap();
    assert!(decode_icon(&oversized).is_none());
    let mut cache = EffectCache::default();
    cache.items.get_mut().insert("fixture".into(), Some(Arc::new(icon)));
    let mut retired = Vec::new();
    cache.invalidate(None, None, &mut retired);
    assert!(cache.items.get_mut().is_empty());
    assert_eq!(retired.len(), 1);
}

pub(crate) fn color(raw: &str, theme: &NakrothTheme) -> Option<Rgba> {
    let text = raw.trim();
    if let Some(hex) = text.strip_prefix('#') {
        if matches!(hex.len(), 3 | 4) && hex.is_ascii() {
            let expanded: String = hex.chars().flat_map(|c| [c, c]).collect();
            return theme_core::parse_hex_rgba(&expanded);
        }
        return theme_core::parse_hex_rgba(hex);
    }
    if let Some(rgb) = text
        .strip_prefix("rgba(")
        .or_else(|| text.strip_prefix("rgb("))
    {
        let mut channels = rgb.strip_suffix(')')?.split(',');
        let component = |value: &str, scale: f32| {
            let value = value.trim();
            let n = if let Some(percent) = value.strip_suffix('%') {
                percent.parse::<f32>().ok()? / 100.
            } else {
                value.parse::<f32>().ok()? / scale
            };
            n.is_finite().then(|| n.clamp(0., 1.))
        };
        let result = Rgba {
            r: component(channels.next()?, 255.)?,
            g: component(channels.next()?, 255.)?,
            b: component(channels.next()?, 255.)?,
            a: component(channels.next().unwrap_or("1"), 1.)?,
        };
        return channels.next().is_none().then_some(result);
    }
    Some(match text {
        "red" => gpui::rgb(0xff0000),
        "green" => gpui::rgb(0x008000),
        "blue" => gpui::rgb(0x0000ff),
        "orange" => gpui::rgb(0xffa500),
        "yellow" => gpui::rgb(0xffff00),
        "white" => gpui::rgb(0xffffff),
        "black" => gpui::rgb(0),
        "grey" | "gray" => gpui::rgb(0x808080),
        "transparent" => gpui::rgba(0),
        "foreground" | "editor.foreground" => theme.text_primary,
        "editor.background" => theme.bg_editor,
        "editorError.foreground"
        | "errorForeground"
        | "gitDecoration.deletedResourceForeground" => theme.accent_danger,
        "editorWarning.foreground" | "gitDecoration.modifiedResourceForeground" => {
            theme.syntax.function
        }
        "editorInfo.foreground" | "textLink.foreground" | "focusBorder" => theme.accent_primary,
        "gitDecoration.addedResourceForeground" | "gitDecoration.untrackedResourceForeground" => {
            theme.accent_emerald
        }
        "editor.selectionBackground" | "editor.wordHighlightBackground" => theme.accent_subtle_bg,
        "editorLineNumber.foreground"
        | "editorCodeLens.foreground"
        | "descriptionForeground"
        | "editorGhostText.foreground" => theme.text_muted,
        _ => return None,
    })
}

fn byte_at(text: &str, column: usize) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        units += ch.len_utf16();
        if units > column {
            return byte;
        }
    }
    text.len()
}

pub(super) struct Mark<'a> {
    pub span: Range<usize>,
    pub highlight: HighlightStyle,
    whole: bool,
    pub gutter: Option<&'a str>,
    icons: [Option<&'a str>; 2],
    radius: f32,
    background: Option<Rgba>,
    border: Option<Rgba>,
    border_width: f32,
    before: Option<(&'a str, Rgba)>,
    replacement_text: Option<(&'a str, Rgba)>,
    icon_offsets: [Option<usize>; 2],
    after: Option<(&'a str, Rgba)>,
}

pub(super) fn line_marks<'a>(
    visible: &[(&'a Value, &'a Decoration)],
    row: usize,
    text: &str,
    theme: &NakrothTheme,
) -> Vec<Mark<'a>> {
    let variant = if theme.is_light { "light" } else { "dark" };
    visible
        .iter()
        .copied()
        .filter(|(_, d)| d.start.0 <= row && row <= d.end.0)
        .take(128)
        .map(|(base, d)| {
            let layers = [&d.options[variant], &d.options, &base[variant], base];
            let property = |name: &str| layers.into_iter().find_map(|layer| layer.get(name));
            let string = |name: &str| property(name).and_then(Value::as_str).unwrap_or_default();
            let label = |side: &str| {
                let content = layers
                    .into_iter()
                    .find_map(|layer| layer[side]["contentText"].as_str())?
                    .lines()
                    .next()?;
                let fg = layers
                    .into_iter()
                    .find_map(|layer| layer[side]["color"].as_str().and_then(|s| color(s, theme)));
                Some((content, fg.unwrap_or(theme.text_muted)))
            };
            let whole = property("isWholeLine") == Some(&Value::Bool(true));
            let from = if row == d.start.0 {
                byte_at(text, d.start.1)
            } else {
                0
            };
            let to = if row == d.end.0 {
                byte_at(text, d.end.1)
            } else {
                text.len()
            };
            let decoration = string("textDecoration");
            let replace = !whole && from < to && d.start.0 == d.end.0 && decoration.split(';').any(|part| {
                part.split_once(':').is_some_and(|(key, value)| key.trim() == "display" && value.trim() == "none")
            });
            let line_color = decoration
                .split_whitespace()
                .find_map(|s| color(s, theme))
                .map(Into::into);
            let highlight = HighlightStyle {
                color: color(string("color"), theme).map(Into::into),
                font_weight: matches!(string("fontWeight"), "bold" | "700" | "800" | "900")
                    .then_some(gpui::FontWeight::BOLD),
                font_style: (string("fontStyle") == "italic").then_some(gpui::FontStyle::Italic),
                fade_out: string("opacity")
                    .parse::<f32>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .map(|n| 1. - n.clamp(0., 1.)),
                underline: decoration
                    .contains("underline")
                    .then_some(gpui::UnderlineStyle {
                        thickness: px(1.),
                        color: line_color,
                        wavy: decoration.contains("wavy"),
                    }),
                strikethrough: decoration.contains("line-through").then_some(
                    gpui::StrikethroughStyle {
                        thickness: px(1.),
                        color: line_color,
                    },
                ),
                ..Default::default()
            };
            Mark {
                span: if whole { 0..text.len() } else { from..to },
                highlight,
                whole,
                gutter: property("gutterIconPath").and_then(Value::as_str),
                icons: ["before", "after"].map(|name| {
                    if (name == "before" && row != d.start.0) || (name == "after" && row != d.end.0) { return None; }
                    layers
                        .into_iter()
                        .find_map(|layer| layer[name]["contentIconPath"].as_str())
                }),
                radius: string("borderRadius")
                    .trim_end_matches("px")
                    .parse::<f32>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .unwrap_or_default()
                    .clamp(0., 32.),
                background: color(string("backgroundColor"), theme),
                border_width: ["borderWidth", "outlineWidth", "border", "outline"].into_iter()
                    .flat_map(|key| string(key).split_whitespace())
                    .find_map(|token| token.trim_end_matches("px").parse::<f32>().ok().filter(|n| n.is_finite()))
                    .unwrap_or(1.).clamp(0., 8.),
                border: color(string("borderColor"), theme)
                    .or_else(|| color(string("outlineColor"), theme))
                    .or_else(|| {
                        string("border")
                            .split_whitespace()
                            .chain(string("outline").split_whitespace())
                            .find_map(|s| color(s, theme))
                    }),
                icon_offsets: [None; 2],
                before: (!replace && row == d.start.0).then(|| label("before")).flatten(),
                replacement_text: replace.then(|| label("before").or_else(|| label("after"))).flatten(),
                after: (row == d.end.0 && (!replace || label("before").is_some())).then(|| label("after")).flatten(),
            }
        })
        .collect()
}

impl Mark<'_> {
    fn inline(&self) -> bool {
        self.before.is_some() || self.after.is_some() || self.replacement_text.is_some()
            || self.icons.iter().any(Option::is_some)
    }
}

fn project_line(source: &str, marks: &[Mark<'_>], icon_cells: usize) -> Option<ProjectedLine> {
    let mut edits = Vec::new();
    let space = " ".repeat(icon_cells);
    for (index, mark) in marks.iter().filter(|m| m.inline()).enumerate() {
        let id = index * 4;
        let a = mark.span.start;
        let b = mark.span.end;
        if mark.icons[0].is_some() { edits.push((a..a, space.as_str(), id + 2)); }
        if let Some((s, _)) = mark.before { edits.push((a..a, s, id)); }
        if let Some((s, _)) = mark.replacement_text { edits.push((a..b, s, id)); }
        if let Some((s, _)) = mark.after { edits.push((b..b, s, id + 1)); }
        if mark.icons[1].is_some() { edits.push((b..b, space.as_str(), id + 3)); }
    }
    (!edits.is_empty()).then(|| ProjectedLine::new(source, edits))
}

impl EffectCache {
    pub(super) fn layout(&self, mut layout: Layout, buffer: &editor_core::TextBuffer, path: &str,
        right: bool, theme: &NakrothTheme, icons: usize, store: &vsix_ext::decorations::Decorations) -> Layout {
        let mut cache = self.layouts[right as usize].borrow_mut();
        let key = LayoutKey { buffer: buffer.id, version: buffer.version, path: path.to_owned(),
            cols: layout.cols, tab: layout.tab, light: theme.is_light, icon_cells: icons };
        if let Some((_, hit)) = cache.as_ref().filter(|(k, _)| k == &key) { return hit.clone(); }
        let mut rows = BTreeMap::<usize, Vec<_>>::new();
        for (style, d) in store.visible(path, 0..buffer.len_lines()) {
            if ![style, &d.options].into_iter().any(|s| [s, &s[if theme.is_light { "light" } else { "dark" }]]
                .into_iter().any(|v| v.get("before").is_some() || v.get("after").is_some())) { continue; }
            rows.entry(d.start.0).or_default().push((style, d));
            if d.end.0 != d.start.0 && d.end.0 < buffer.len_lines() {
                rows.entry(d.end.0).or_default().push((style, d));
            }
        }
        let lines = rows.into_iter().filter_map(|(row, items)| {
            let text = buffer.line_text(row);
            let marks = line_marks(&items, row, &text, theme);
            Some((row, project_line(&text, &marks, icons)?))
        }).collect();
        layout.project(lines, buffer);
        *cache = Some((key, layout.clone()));
        layout
    }
}

pub(super) fn project_marks(line: &ProjectedLine, marks: &mut [Mark<'_>], colors: &mut [(Range<usize>, Rgba)])
    -> Vec<(Range<usize>, HighlightStyle)> {
    for (range, _) in colors {
        *range = line.display_range(range.clone());
    }
    let mut inline = Vec::new();
    for mark in marks {
        mark.span = line.display_range(mark.span.clone());
        if mark.inline() { inline.push(mark); }
    }
    let mut styles = Vec::new();
    for span in &line.spans {
        let Some(mark) = inline.get_mut(span.id / 4) else { continue };
        let part = span.id % 4;
        if part >= 2 {
            mark.icon_offsets[part - 2] = Some(span.display.start);
            continue;
        }
        let label = if part == 0 { mark.replacement_text.or(mark.before) } else { mark.after };
        if let Some((_, color)) = label {
            styles.push((span.display.clone(), HighlightStyle {
                color: Some(color.into()),
                font_style: (part == 0 && mark.replacement_text.is_some()).then_some(gpui::FontStyle::Italic),
                ..Default::default()
            }));
        }
    }
    styles
}

pub(super) fn overview_ruler(
    decorations: &vsix_ext::decorations::Decorations,
    path: &str,
    theme: &NakrothTheme,
    rows: usize,
) -> Option<Div> {
    let mut segments = Vec::new();
    let rows = rows.max(1);
    for (start, end, lane, raw) in decorations.overview(path, theme.is_light) {
        if start >= rows { continue; }
        let Some(tint) = color(raw, theme) else { continue };
        segments.push((start, end.min(rows - 1), lane, tint));
    }
    if segments.is_empty() { return None; }
    Some(div().absolute().right_0().top_0().h_full().w(px(9.)).overflow_hidden()
        .child(gpui::canvas(|_, _, _| (), move |bounds, (), window, _| {
            let height: f32 = bounds.size.height.into();
            let scale = height / rows as f32;
            for &(start, end, lane, tint) in &segments {
                let y = (start as f32 * scale).min((height - 2.).max(0.));
                let h = ((end - start + 1) as f32 * scale).max(2.).min(height - y);
                for slot in 0..3 {
                    if lane & (1 << slot) == 0 { continue; }
                    let pos = bounds.origin + gpui::point(px(slot as f32 * 3.), px(y));
                    let rect = gpui::Bounds::new(pos, gpui::size(px(3.), px(h)));
                    window.paint_quad(gpui::fill(rect, tint));
                }
            }
        }).size_full()))
}

pub(super) fn paint(
    row: Div,
    marks: &[Mark<'_>],
    segment: &Range<usize>,
    end: usize,
    x_at: impl Fn(usize) -> f32,
    effects: &EffectCache,
    runtime: &vsix_ext::runtime::VsixLanguageRuntime,
    line_h: f32,
) -> Div {
    let mut row = row;
    for mark in marks {
        let from = mark.span.start.max(segment.start);
        let to = mark.span.end.min(segment.end);
        if (mark.whole || from < to) && (mark.background.is_some() || mark.border.is_some()) {
            let mut layer = div().absolute().top_0().h_full().rounded(px(mark.radius));
            layer = if mark.whole {
                layer.left_0().w_full()
            } else {
                let x = x_at(from);
                layer.left(px(x)).w(px((x_at(to) - x).max(1.)))
            };
            if let Some(bg) = mark.background {
                layer = layer.bg(bg);
            }
            if let Some(border) = mark.border {
                layer = layer.border(px(mark.border_width)).border_color(border);
            }
            row = row.child(layer);
        }
        for (side, icon) in mark.icons.iter().enumerate() {
            let Some(icon) = icon else { continue };
            let Some(byte) = mark.icon_offsets[side] else { continue };
            if !segment.contains(&byte) && !(byte == end && segment.end == end) {
                continue;
            }
            let size = line_h.clamp(10., 48.);
            if let Some(image) = effects.image(icon, runtime, size) {
                row = row.child(div().absolute().top_0().left(px(x_at(byte))).child(image));
            }
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const APNG_ICON: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAACGFjVEwAAAACAAAAAPONk3AAAAAaZmNUTAAAAAAAAAAIAAAACAAAAAAAAAAAAAMAGQIApNiWqQAAACRJREFUeJxj/M/A8J8BCTCCEQIwIXOwAcoVsDCiuADiCDq7AQCXwQMTWoqiPwAAABpmY1RMAAAAAQAAAAYAAAAIAAAAAgAAAAAAFwBkAgA68xlrAAAAGWZkQVQAAAACeJxjZGD4f4IBC2DCJjh4JQBkcgHXThHQ/QAAAABJRU5ErkJggg==";
    const WEBP_ICON: &str = "data:image/webp;base64,UklGRogAAABXRUJQVlA4WAoAAAASAAAABwAABwAAQU5JTQYAAAAAAAAAAABBTk1GLAAAAAAAAAAAAAMAAAcAAHgAAANWUDhMEwAAAC8DwAEAD7D/8x/zHxXmIaL/8QAAQU5NRigAAAABAAAAAAAFAAAHAADmAAACVlA4TA8AAAAvBcABEAcQ0f8iByKi/wEA";

    fn pixel_rgba(icon: &Icon, frame: usize, x: u32, y: u32) -> [u8; 4] {
        let width = icon.image.size(frame).width.0 as u32;
        let bytes = icon.image.as_bytes(frame).unwrap();
        let i = ((y * width + x) * 4) as usize;
        [bytes[i + 2], bytes[i + 1], bytes[i], bytes[i + 3]]
    }

    #[test]
    fn animated_webp_and_apng_icons_keep_order_delays_and_transparency() {
        for (uri, label) in [(APNG_ICON, "apng"), (WEBP_ICON, "webp")] {
            let bytes = vsix_ext::decorations::icon_bytes(uri).unwrap();
            let icon = decode_icon(&bytes).unwrap_or_else(|| panic!("{label} fixture must decode"));
            assert_eq!(icon.image.frame_count(), 2, "{label}");
            assert_eq!(icon.ends, vec![120, 350], "{label}");
            assert_eq!((icon.image.size(0).width.0, icon.image.size(0).height.0), (8, 8), "{label}");
            assert_eq!(icon.frame(119), (0, true), "{label}");
            assert_eq!(icon.frame(120), (1, true), "{label}");
            assert_eq!(icon.frame(349), (1, true), "{label}");
            assert_eq!(icon.frame(350), (0, true), "{label}");
            assert_eq!(pixel_rgba(&icon, 0, 0, 0), [255, 0, 0, 255], "{label}");
            assert_eq!(pixel_rgba(&icon, 0, 0, 4), [0, 255, 0, 255], "{label}");
            assert_eq!(pixel_rgba(&icon, 0, 5, 0), [0, 0, 0, 0], "{label}");
            assert_eq!(pixel_rgba(&icon, 1, 0, 0), [0, 0, 0, 0], "{label}");
            assert_eq!(pixel_rgba(&icon, 1, 3, 0), [0, 0, 255, 200], "{label}");
            assert!(decode_icon(&bytes[..bytes.len() / 2]).is_none(), "truncated {label}");
        }
    }

    #[test]
    fn animated_icon_sampling_preserves_total_duration_and_limits_frames() {
        use image::{Delay, Frame};
        let mut bytes = Vec::new();
        {
            let mut gif = image::codecs::gif::GifEncoder::new(&mut bytes);
            for i in 0..100u8 {
                let frame = image::RgbaImage::from_pixel(1, 1, image::Rgba([i, 0, 0, 255]));
                gif.encode_frame(Frame::from_parts(
                    frame,
                    0,
                    0,
                    Delay::from_numer_denom_ms(10, 1),
                )).unwrap();
            }
        }
        let icon = decode_icon(&bytes).unwrap();
        let count = icon.image.frame_count();
        assert!((32..=64).contains(&count), "{count} frames retained");
        let duration: u128 = (0..count)
            .map(|i| std::time::Duration::from(icon.image.delay(i)).as_millis())
            .sum();
        assert_eq!(duration, 1000);
        let mut previous = 0;
        for i in 0..count {
            let red = pixel_rgba(&icon, i, 0, 0)[0];
            assert!(red >= previous, "frame order {i}: {red} after {previous}");
            previous = red;
        }
        assert_eq!(previous, 98);
        assert!(icon.bytes <= 64 * 4);
    }

    #[test]
    fn inline_translation_replaces_only_the_utf16_key_and_preserves_suffix() {
        let theme = NakrothTheme::default();
        let source = "😀key();";
        let d = Decoration {
            start: (0, 2), end: (0, 5),
            options: json!({"before":{"contentText":"terjemahan panjang"},"after":{"contentText":"!"}}),
        };
        let style = json!({"textDecoration":"none; display: none;"});
        let marks = line_marks(&[(&style, &d)], 0, source, &theme);
        let projection = project_line(source, &marks, 2).unwrap();
        assert_eq!(projection.text, "😀terjemahan panjang!();");
        assert_eq!(projection.source_byte("😀terjemahan panjang!".len()), 7);
    }

    #[test]
    fn decorations_resolve_utf16_and_theme_overrides() {
        let theme = NakrothTheme::default();
        let d = Decoration {
            start: (1, 2),
            end: (1, 99),
            options: json!({"after":{"contentText":"note"}}),
        };
        let style = json!({"backgroundColor":"rgba(10,20,30,0.5)", "dark":{"color":"#abc"}, "light":{"color":"#abc"}, "textDecoration":"underline wavy"});
        let marks = line_marks(&[(&style, &d)], 1, "😀a\t", &theme);
        assert_eq!(marks[0].span, 4..6);
        assert_eq!(marks[0].background.unwrap().a, 0.5);
        assert_eq!(marks[0].highlight.color, Some(gpui::rgb(0xaabbcc).into()));
        assert!(marks[0].highlight.underline.unwrap().wavy);
        assert_eq!(marks[0].after.unwrap().0, "note");
    }

    #[cfg(windows)]
    fn sample_screen_pixel(window: &gpui::Window, x: i32, y: i32) -> Option<[u8; 3]> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use std::ffi::c_void;
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Point { x: i32, y: i32 }
        #[link(name = "user32")]
        extern "system" {
            fn ClientToScreen(w: *mut c_void, p: *mut Point) -> i32;
            fn WindowFromPoint(p: Point) -> *mut c_void;
            fn IsChild(parent: *mut c_void, child: *mut c_void) -> i32;
            fn GetDC(w: *mut c_void) -> *mut c_void;
            fn ReleaseDC(w: *mut c_void, dc: *mut c_void) -> i32;
        }
        #[link(name = "gdi32")]
        extern "system" { fn GetPixel(dc: *mut c_void, x: i32, y: i32) -> u32; }
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return None };
        let RawWindowHandle::Win32(handle) = handle.as_raw() else { return None };
        let hwnd = handle.hwnd.get() as *mut c_void;
        let mut point = Point { x, y };
        // SAFETY: the GPUI window owns this handle on the probe thread; release the temporary DC immediately.
        unsafe {
            if ClientToScreen(hwnd, &mut point) == 0 { return None; }
            let front = WindowFromPoint(point);
            if front != hwnd && IsChild(hwnd, front) == 0 { return None; }
            let dc = GetDC(std::ptr::null_mut());
            if dc.is_null() { return None; }
            let color = GetPixel(dc, point.x, point.y);
            ReleaseDC(std::ptr::null_mut(), dc);
            Some([(color & 255) as u8, ((color >> 8) & 255) as u8, ((color >> 16) & 255) as u8])
        }
    }

    #[test]
    #[ignore = "requires Windows desktop and an isolated GPUI process"]
    #[cfg(windows)]
    fn animated_decoration_icon_paints_frames_pauses_hidden_and_resumes() {
        use gpui::{Application, Bounds, Context, Window, WindowBounds, WindowOptions, size};
        use std::cell::Cell;
        use std::rc::Rc;
        use std::time::{Duration, Instant};
        struct Probe {
            cache: EffectCache,
            runtime: vsix_ext::runtime::VsixLanguageRuntime,
            show: bool,
            renders: Rc<Cell<u64>>,
        }
        impl Render for Probe {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.renders.set(self.renders.get() + 1);
                div().size_full().bg(gpui::rgb(0x000000)).when(self.show, |root| {
                    root.child(div().absolute().top(px(0.)).left(px(0.)).child(
                        self.cache.image(APNG_ICON, &self.runtime, 32.0).expect("fixture icon decodes"),
                    ))
                })
            }
        }
        fn classify(color: Option<[u8; 3]>) -> Option<&'static str> {
            let [r, g, b] = color?;
            if r > 200 && g < 60 && b < 60 { Some("red") }
            else if b > 120 && r < 40 && g < 40 { Some("blue") }
            else { None }
        }
        let passed = Rc::new(Cell::new(false));
        let success = passed.clone();
        Application::new().run(move |cx: &mut gpui::App| {
            let opts = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(120.), px(90.)),
                    cx,
                ))),
                focus: true,
                ..Default::default()
            };
            let renders = Rc::new(Cell::new(0));
            let view_renders = renders.clone();
            let handle = cx.open_window(opts, move |_, cx| {
                cx.new(|_| Probe {
                    cache: EffectCache::default(),
                    runtime: vsix_ext::runtime::VsixLanguageRuntime::default(),
                    show: true,
                    renders: view_renders,
                })
            }).unwrap();
            cx.spawn(async move |cx| {
                let start = Instant::now();
                let (mut saw_red, mut saw_blue, mut transitions) = (false, false, 0u32);
                let mut last = None;
                while start.elapsed() < Duration::from_secs(4) {
                    cx.background_executor().timer(Duration::from_millis(15)).await;
                    let color = handle.update(cx, |_, window, cx| {
                        if !window.is_window_active() { window.activate_window(); cx.notify(); }
                        classify(sample_screen_pixel(window, 12, 12))
                    }).ok().flatten();
                    if let Some(color) = color {
                        saw_red |= color == "red";
                        saw_blue |= color == "blue";
                        if last != Some(color) { transitions += 1; last = Some(color); }
                        if saw_red && saw_blue && transitions >= 3 { break; }
                    }
                }
                let mut ok = saw_red && saw_blue && transitions >= 3;
                let mut hidden = (0, 0);
                let mut resumed = false;
                if ok {
                    let _ = handle.update(cx, |probe, _, cx| { probe.show = false; cx.notify(); });
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                    hidden.0 = renders.get();
                    cx.background_executor().timer(Duration::from_millis(450)).await;
                    hidden.1 = renders.get();
                    if hidden.1 != hidden.0 { ok = false; }
                    let _ = handle.update(cx, |probe, _, cx| { probe.show = true; cx.notify(); });
                    let resumed_at = Instant::now();
                    let mut previous = None;
                    while resumed_at.elapsed() < Duration::from_secs(2) {
                        cx.background_executor().timer(Duration::from_millis(15)).await;
                        let color = handle.update(cx, |_, window, cx| {
                            if !window.is_window_active() { window.activate_window(); cx.notify(); }
                            classify(sample_screen_pixel(window, 12, 12))
                        }).ok().flatten();
                        if let Some(color) = color {
                            if previous.is_some_and(|previous| previous != color) { resumed = true; break; }
                            previous = Some(color);
                        }
                    }
                    if !resumed { ok = false; }
                }
                let diag = if ok { None } else {
                    handle.update(cx, |_, window, _| {
                        (window.is_window_active(), sample_screen_pixel(window, 12, 12),
                            sample_screen_pixel(window, 4, 4), sample_screen_pixel(window, 24, 24))
                    }).ok()
                };
                eprintln!(
                    "GPUI animated icon probe ok={ok} red={saw_red} blue={saw_blue} transitions={transitions} hidden_renders={hidden:?} resumed={resumed} renders={} diag={diag:?}",
                    renders.get()
                );
                if ok { success.set(true); }
                let _ = cx.update(|cx| cx.quit());
            }).detach();
        });
        assert!(passed.get(), "animated decoration icon must paint frames, pause hidden and resume");
    }
}
