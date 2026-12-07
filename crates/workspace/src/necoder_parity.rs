//! Patterns and core components ported/adapted from `iKora128/necoder` for Nakroth v1.1.8:
//! - `RecordedBounds`: transparent GPUI `Element` recording actual painted `Bounds<Pixels>`
//! - `ChatTranscriptSelection`: cross-block drag-select & `Ctrl+C` copy across User/Thinking/AI blocks
//! - `user_prompt_is_foldable` / `user_prompt_preview`: auto-fold long user messages
//! - Inline AI Markdown image + Computer Use screenshot path resolution (with 0-byte guard)
//! - OSC 52 clipboard sequence parsing & base64 UTF-8 decoding
//! - Exact painted-bounds terminal `(row, col)` cell hit-testing

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Point, Window,
};

/// Transparent GPUI element wrapper (adapted from `iKora128/necoder` `agent_panel.rs`)
/// that records the exact painted `Bounds<Pixels>` of its child during `paint()`.
/// Because it passes the child's `LayoutId` straight through, layout and wrapping are untouched.
pub struct RecordedBounds {
    child: AnyElement,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl RecordedBounds {
    pub fn new(child: impl IntoElement, bounds: Rc<Cell<Option<Bounds<Pixels>>>>) -> Self {
        Self {
            child: child.into_any_element(),
            bounds,
        }
    }
}

impl IntoElement for RecordedBounds {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for RecordedBounds {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.bounds.set(Some(bounds));
        self.child.paint(window, cx);
    }
}

/// One selectable text region in the AI chat transcript (User bubble, Thinking, or AI Markdown block).
#[derive(Clone)]
pub struct ChatSelectableRegion {
    pub id: usize,
    pub text: String,
    pub bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

#[derive(Clone)]
pub struct PinnedUserPromptEntry {
    pub block_idx: usize,
    pub text: String,
    pub bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

/// Cross-block & line/character-level drag-select state for Nakroth AI chat transcripts.
#[derive(Clone, Default)]
pub struct ChatTranscriptSelection {
    pub regions: Rc<RefCell<Vec<ChatSelectableRegion>>>,
    pub user_prompts: Rc<RefCell<Vec<PinnedUserPromptEntry>>>,
    pub scroll_container_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub anchor_id: Option<usize>,
    pub end_id: Option<usize>,
    pub anchor_point: Option<(f32, f32)>,
    pub end_point: Option<(f32, f32)>,
    pub dragging: bool,
    pub drag_origin: Option<(f32, f32)>,
}

impl ChatTranscriptSelection {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets per-frame recorded regions before rendering the transcript body.
    pub fn begin_frame(&self) {
        if let Ok(mut guard) = self.regions.try_borrow_mut() {
            guard.clear();
        }
        if let Ok(mut up) = self.user_prompts.try_borrow_mut() {
            up.clear();
        }
    }

    /// Registers a `UserBubble` for sticky "pinned prompt follows reading position" tracking.
    pub fn register_user_prompt(
        &self,
        block_idx: usize,
        text: String,
        bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    ) {
        if let Ok(mut up) = self.user_prompts.try_borrow_mut() {
            up.push(PinnedUserPromptEntry {
                block_idx,
                text,
                bounds,
            });
        }
    }

    /// Returns the instruction prompt whose answer is currently scrolled into view at the top.
    pub fn pinned_prompt_above_fold(&self) -> Option<(usize, String)> {
        let vp = self.scroll_container_bounds.get()?;
        let vp_top: f32 = vp.origin.y.into();
        let up = self.user_prompts.try_borrow().ok()?;
        let mut best: Option<(usize, String)> = None;
        for entry in up.iter() {
            let Some(b) = entry.bounds.get() else {
                continue;
            };
            let b_top: f32 = b.origin.y.into();
            if b_top < vp_top - 4.0 {
                best = Some((entry.block_idx, entry.text.clone()));
            }
        }
        best
    }

    /// Registers a rendered text region and returns the `Rc<Cell>` to attach via `RecordedBounds`.
    pub fn register_region(&self, id: usize, text: String) -> Rc<Cell<Option<Bounds<Pixels>>>> {
        let cell = Rc::new(Cell::new(None));
        if let Ok(mut guard) = self.regions.try_borrow_mut() {
            guard.push(ChatSelectableRegion {
                id,
                text,
                bounds: cell.clone(),
            });
        }
        cell
    }

    pub fn has_selection(&self) -> bool {
        self.anchor_id.is_some() && self.end_id.is_some()
    }

    pub fn clear(&mut self) {
        self.anchor_id = None;
        self.end_id = None;
        self.anchor_point = None;
        self.end_point = None;
        self.dragging = false;
        self.drag_origin = None;
    }

    pub fn selected_range(&self) -> Option<(usize, usize)> {
        let a = self.anchor_id?;
        let b = self.end_id?;
        Some(if a <= b { (a, b) } else { (b, a) })
    }

    pub fn is_region_selected(&self, id: usize) -> bool {
        if let Some((lo, hi)) = self.selected_range() {
            id >= lo && id <= hi
        } else {
            false
        }
    }

    /// Finds the region whose painted `Bounds` contains `pos`, or vertically nearest region while dragging.
    pub fn hit_test(&self, pos: Point<Pixels>, allow_nearest: bool) -> Option<usize> {
        let guard = self.regions.try_borrow().ok()?;
        let px_x: f32 = pos.x.into();
        let px_y: f32 = pos.y.into();

        let mut nearest: Option<(f32, usize)> = None;
        for reg in guard.iter() {
            let Some(b) = reg.bounds.get() else {
                continue;
            };
            let top: f32 = b.origin.y.into();
            let bottom: f32 = (b.origin.y + b.size.height).into();
            let left: f32 = b.origin.x.into();
            let right: f32 = (b.origin.x + b.size.width).into();

            if px_y >= top && px_y <= bottom && px_x >= left - 16.0 && px_x <= right + 16.0 {
                return Some(reg.id);
            }
            if allow_nearest {
                let dy = if px_y < top {
                    top - px_y
                } else if px_y > bottom {
                    px_y - bottom
                } else {
                    0.0
                };
                if nearest.map(|(best, _)| dy < best).unwrap_or(true) {
                    nearest = Some((dy, reg.id));
                }
            }
        }
        if allow_nearest {
            nearest.map(|(_, id)| id)
        } else {
            None
        }
    }

    pub fn on_mouse_down(&mut self, pos: Point<Pixels>, shift: bool) -> bool {
        let hit = self.hit_test(pos, false);
        let px_x: f32 = pos.x.into();
        let px_y: f32 = pos.y.into();
        if let Some(id) = hit {
            if shift && self.anchor_id.is_some() {
                self.end_id = Some(id);
                self.end_point = Some((px_x, px_y));
                self.dragging = false;
            } else {
                self.anchor_id = Some(id);
                self.end_id = None;
                self.anchor_point = Some((px_x, px_y));
                self.end_point = Some((px_x, px_y));
                self.dragging = true;
                self.drag_origin = Some((px_x, px_y));
            }
            true
        } else {
            let had = self.has_selection();
            self.clear();
            had
        }
    }

    pub fn on_mouse_move(&mut self, pos: Point<Pixels>) -> bool {
        if !self.dragging {
            return false;
        }
        let px_x: f32 = pos.x.into();
        let px_y: f32 = pos.y.into();
        if let Some((ox, oy)) = self.drag_origin {
            if (px_x - ox).abs() < 4.0 && (px_y - oy).abs() < 4.0 && self.end_id.is_none() {
                return false;
            }
        }
        self.end_point = Some((px_x, px_y));
        if let Some(hit) = self.hit_test(pos, true) {
            self.end_id = Some(hit);
            return true;
        }
        false
    }

    pub fn on_mouse_up(&mut self) -> bool {
        if !self.dragging {
            return false;
        }
        self.dragging = false;
        self.drag_origin = None;
        if self.end_id.is_none() {
            // Simple click without dragging clears anchor so it doesn't stick.
            self.anchor_id = None;
            self.anchor_point = None;
            self.end_point = None;
        }
        true
    }

    /// Concatenates the selected lines/characters across selected regions in screen order.
    pub fn selected_text(&self) -> Option<String> {
        let (lo, hi) = self.selected_range()?;
        let guard = self.regions.try_borrow().ok()?;
        let mut selected: Vec<&ChatSelectableRegion> = guard
            .iter()
            .filter(|r| r.id >= lo && r.id <= hi && !r.text.trim().is_empty())
            .collect();
        if selected.is_empty() {
            return None;
        }
        selected.sort_by_key(|r| r.id);
        selected.dedup_by_key(|r| r.id);

        if selected.len() == 1 {
            let reg = selected[0];
            if let (Some(b), Some((ax, ay)), Some((ex, ey))) =
                (reg.bounds.get(), self.anchor_point, self.end_point)
            {
                let top: f32 = b.origin.y.into();
                let h: f32 = b.size.height.into();
                let left: f32 = b.origin.x.into();
                let w: f32 = b.size.width.into();
                let lines: Vec<&str> = reg.text.lines().collect();
                if h > 4.0 && lines.len() > 1 {
                    let y0 = ay.min(ey);
                    let y1 = ay.max(ey);
                    let r0 = (((y0 - top) / h).clamp(0.0, 0.999) * lines.len() as f32) as usize;
                    let r1 = (((y1 - top) / h).clamp(0.0, 0.999) * lines.len() as f32) as usize;
                    let (lo_r, hi_r) = (r0.min(r1), r0.max(r1).min(lines.len() - 1));
                    // If user dragged across almost full height, return full block; otherwise slice exact lines
                    if lo_r > 0 || hi_r + 1 < lines.len() {
                        let sub = lines[lo_r..=hi_r].join("\n");
                        if !sub.trim().is_empty() {
                            return Some(sub);
                        }
                    }
                } else if lines.len() == 1 && w > 8.0 {
                    let span_w = (ex - ax).abs();
                    if span_w < w * 0.72 {
                        let chars: Vec<char> = lines[0].chars().collect();
                        if chars.len() > 4 {
                            let x0 = ax.min(ex);
                            let x1 = ax.max(ex);
                            let c0 = (((x0 - left) / w).clamp(0.0, 0.99) * chars.len() as f32) as usize;
                            let c1 = ((((x1 - left) / w).clamp(0.01, 1.0) * chars.len() as f32).ceil() as usize)
                                .min(chars.len());
                            if c1 > c0 {
                                let slice: String = chars[c0..c1].iter().collect();
                                if !slice.trim().is_empty() {
                                    return Some(slice);
                                }
                            }
                        }
                    }
                }
            }
        }

        let joined = selected
            .into_iter()
            .map(|r| r.text.trim_end())
            .collect::<Vec<_>>()
            .join("\n\n");
        if joined.trim().is_empty() {
            None
        } else {
            Some(joined)
        }
    }
}

/// Auto-fold threshold matching `iKora128/necoder`'s `user_entry_foldable`.
pub fn user_prompt_is_foldable(text: &str) -> bool {
    let lines = text.lines().count();
    lines > 6 || text.chars().count() > 420
}

/// Builds a concise 4-line preview + total line count for a folded long user prompt.
pub fn user_prompt_preview(text: &str) -> (String, usize) {
    let lines: Vec<&str> = text.lines().collect();
    let total_lines = lines.len().max(1);
    let mut preview_lines: Vec<String> = Vec::new();
    let mut char_budget = 320usize;
    for ln in lines.iter().take(4) {
        if char_budget == 0 {
            break;
        }
        let c_count = ln.chars().count();
        if c_count <= char_budget {
            preview_lines.push((*ln).to_string());
            char_budget = char_budget.saturating_sub(c_count);
        } else {
            let cut: String = ln.chars().take(char_budget).collect();
            preview_lines.push(format!("{cut}…"));
            char_budget = 0;
        }
    }
    let mut preview = preview_lines.join("\n");
    if lines.len() > 4 && !preview.ends_with('…') {
        preview.push_str(" …");
    }
    (preview, total_lines)
}

/// Parses standalone Markdown image syntax `![alt](src)` or HTML `<img src="..." alt="...">`.
pub fn parse_chat_image_line(trimmed: &str) -> Option<(String, String)> {
    if let Some(rest) = trimmed.strip_prefix("![") {
        if let Some(mid) = rest.find("](") {
            let alt = rest[..mid].trim().to_string();
            let tail = &rest[mid + 2..];
            if let Some(end) = tail.rfind(')') {
                let raw_src = tail[..end].trim();
                // Strip optional markdown title `"..."` after whitespace
                let src = raw_src
                    .split(" \"")
                    .next()
                    .unwrap_or(raw_src)
                    .trim()
                    .trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>')
                    .to_string();
                if !src.is_empty() {
                    return Some((alt, src));
                }
            }
        }
    }
    let lc = trimmed.to_ascii_lowercase();
    if lc.starts_with("<img ") && lc.contains("src=") {
        let extract_attr = |attr: &str| -> Option<String> {
            let needle = format!("{attr}=");
            let pos = lc.find(&needle)?;
            let after = trimmed[pos + needle.len()..].trim_start();
            let quote = after.chars().next()?;
            if quote == '"' || quote == '\'' {
                let rest = &after[1..];
                let end = rest.find(quote)?;
                Some(rest[..end].trim().to_string())
            } else {
                let end = after
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .unwrap_or(after.len());
                Some(after[..end].trim().to_string())
            }
        };
        if let Some(src) = extract_attr("src") {
            if !src.is_empty() {
                let alt = extract_attr("alt").unwrap_or_default();
                return Some((alt, src));
            }
        }
    }
    None
}

/// Resolves an image source (`file:///`, absolute Windows/Unix path, or workspace-relative path)
/// to an existing non-empty local file path (protecting GPUI's image decoder against 0-byte files).
pub fn resolve_chat_image_path(src: &str, project_root: &str) -> Option<PathBuf> {
    let trimmed = src.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    }

    let cleaned = if let Some(rest) = trimmed.strip_prefix("file:///") {
        let decoded = rest.replace("%20", " ").replace("%5C", "\\");
        #[cfg(windows)]
        {
            decoded.replace('/', "\\")
        }
        #[cfg(not(windows))]
        {
            format!("/{decoded}")
        }
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        rest.replace("%20", " ")
    } else {
        trimmed.replace("%20", " ")
    };

    let cand = PathBuf::from(&cleaned);
    let resolved = if cand.is_absolute() {
        cand
    } else if !project_root.trim().is_empty() {
        Path::new(project_root).join(&cand)
    } else {
        cand
    };

    let meta = std::fs::metadata(&resolved).ok()?;
    if meta.is_file() && meta.len() > 0 {
        Some(resolved)
    } else {
        None
    }
}

/// Extracts an existing screenshot image path from Computer Use ToolCard output/summary.
pub fn extract_computer_use_image_path(
    tool_name: &str,
    summary: &str,
    full_output: &str,
    project_root: &str,
) -> Option<PathBuf> {
    let lower_tool = tool_name.to_ascii_lowercase();
    let is_visual_tool = lower_tool.contains("screenshot")
        || lower_tool.contains("computer")
        || lower_tool.contains("capture")
        || lower_tool.contains("screen")
        || lower_tool.contains("image")
        || summary.to_ascii_lowercase().contains(".png")
        || full_output.to_ascii_lowercase().contains(".png");
    if !is_visual_tool {
        return None;
    }

    let exts = [".png", ".jpg", ".jpeg", ".webp"];
    for blob in [summary, full_output] {
        for line in blob.lines().take(64) {
            let trimmed = line.trim();
            // Handle JSON-like `"image_path": "..."` or `"path": "..."` or raw path tokens
            for segment in trimmed.split(['"', '\'', '`', '(', ')', ',', ';']) {
                let s = segment.trim();
                let s_lc = s.to_ascii_lowercase();
                if exts.iter().any(|e| s_lc.ends_with(e)) {
                    if let Some(p) = resolve_chat_image_path(s, project_root) {
                        return Some(p);
                    }
                    // Also check whitespace-delimited tail if label precedes path (e.g. `Saved: C:\foo\bar.png`)
                    if let Some(colon_idx) = s.find(": ") {
                        let after = s[colon_idx + 2..].trim();
                        if let Some(p) = resolve_chat_image_path(after, project_root) {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Parses the latest OSC 52 clipboard write (`\x1b]52;<sel>;<base64>\x07` or ST `\x1b\\`) from raw PTY bytes.
pub fn parse_osc52_clipboard(bytes: &[u8]) -> Option<String> {
    let prefix = b"\x1b]52;";
    let mut last_decoded: Option<String> = None;
    let mut i = 0usize;
    while i + prefix.len() < bytes.len() {
        if &bytes[i..i + prefix.len()] == prefix {
            let start = i + prefix.len();
            // Find terminator BEL (0x07) or ST (\x1b\\)
            let mut end = None;
            let mut j = start;
            while j < bytes.len() {
                if bytes[j] == 0x07 {
                    end = Some((j, j + 1));
                    break;
                }
                if bytes[j] == 0x1b && j + 1 < bytes.len() && bytes[j + 1] == b'\\' {
                    end = Some((j, j + 2));
                    break;
                }
                j += 1;
            }
            if let Some((payload_end, next_i)) = end {
                let body = &bytes[start..payload_end];
                if let Some(semi) = body.iter().position(|&b| b == b';') {
                    let b64 = &body[semi + 1..];
                    if !b64.is_empty() && b64 != b"?" {
                        if let Some(decoded) = decode_base64_utf8(b64) {
                            last_decoded = Some(decoded);
                        }
                    }
                }
                i = next_i;
                continue;
            } else {
                break;
            }
        }
        i += 1;
    }
    last_decoded
}

/// Zero-dependency RFC 4648 standard base64 decoder returning UTF-8 string.
pub fn decode_base64_utf8(input: &[u8]) -> Option<String> {
    let mut out = Vec::with_capacity((input.len() * 3) / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for &b in input {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    String::from_utf8(out).ok()
}

/// Converts a window-space mouse point to exact `(row, col)` inside a painted terminal pane.
/// Uses the actual painted `Bounds<Pixels>` recorded by `RecordedBounds`, eliminating manual
/// sidebar/split offset guesswork (`pane_left_est`).
#[allow(clippy::too_many_arguments)]
pub fn terminal_point_to_cell(
    pos: Point<Pixels>,
    painted_bounds: Option<Bounds<Pixels>>,
    fallback_left: f32,
    fallback_top: f32,
    pad_x: f32,
    pad_y: f32,
    char_w: f32,
    row_h: f32,
    max_rows: usize,
    max_cols: usize,
) -> (usize, usize) {
    let mx: f32 = pos.x.into();
    let my: f32 = pos.y.into();
    let (origin_x, origin_y) = if let Some(b) = painted_bounds {
        (f32::from(b.origin.x), f32::from(b.origin.y))
    } else {
        (fallback_left, fallback_top)
    };
    let cw = char_w.max(4.0);
    let rh = row_h.max(8.0);
    let col_raw = ((mx - origin_x - pad_x) / cw).floor().max(0.0) as usize;
    let row_raw = ((my - origin_y - pad_y) / rh).floor().max(0.0) as usize;
    let row = if max_rows == 0 {
        0
    } else {
        row_raw.min(max_rows - 1)
    };
    let col = if max_cols == 0 {
        col_raw
    } else {
        col_raw.min(max_cols - 1)
    };
    (row, col)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[test]
    fn parses_markdown_and_html_chat_images() {
        assert_eq!(
            parse_chat_image_line("![Preview](C:\\Users\\demo\\shot.png)"),
            Some(("Preview".into(), "C:\\Users\\demo\\shot.png".into()))
        );
        assert_eq!(
            parse_chat_image_line("![](assets/logo.png \"Title\")"),
            Some(("".into(), "assets/logo.png".into()))
        );
        assert_eq!(
            parse_chat_image_line("<img src=\"shots/ui.png\" alt=\"Screen\" />"),
            Some(("Screen".into(), "shots/ui.png".into()))
        );
        assert_eq!(parse_chat_image_line("Just normal text"), None);
    }

    #[test]
    fn parses_osc52_clipboard_bel_and_st() {
        // "hello nakroth" -> aGVsbG8gbmFrcm90aA==
        let bel = b"prefix\x1b]52;c;aGVsbG8gbmFrcm90aA==\x07suffix";
        assert_eq!(parse_osc52_clipboard(bel).as_deref(), Some("hello nakroth"));

        // "copied!" -> Y29waWVkIQ==
        let st = b"\x1b]52;c;Y29waWVkIQ==\x1b\\";
        assert_eq!(parse_osc52_clipboard(st).as_deref(), Some("copied!"));

        // Query `?` should not overwrite clipboard
        let query = b"\x1b]52;c;?\x07";
        assert_eq!(parse_osc52_clipboard(query), None);
    }

    #[test]
    fn folds_long_user_prompts_cleanly() {
        assert!(!user_prompt_is_foldable("short prompt\nline 2"));
        let long = (1..=10)
            .map(|i| format!("Line {i} of a long user prompt"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(user_prompt_is_foldable(&long));
        let (prev, total) = user_prompt_preview(&long);
        assert_eq!(total, 10);
        assert!(prev.contains("Line 1"));
        assert!(prev.contains("Line 4"));
        assert!(!prev.contains("Line 9"));
    }

    #[test]
    fn terminal_hit_test_uses_exact_painted_bounds() {
        let b = Bounds {
            origin: point(px(320.0), px(120.0)),
            size: size(px(800.0), px(400.0)),
        };
        // pad_x = 10, pad_y = 6, char_w = 8.0, row_h = 18.0
        // mouse at (320 + 10 + 5*8 + 2, 120 + 6 + 3*18 + 5) => row 3, col 5
        let (r, c) = terminal_point_to_cell(
            point(px(372.0), px(185.0)),
            Some(b),
            0.0,
            0.0,
            10.0,
            6.0,
            8.0,
            18.0,
            24,
            100,
        );
        assert_eq!((r, c), (3, 5));
    }

    #[test]
    fn chat_selection_extracts_ordered_regions() {
        let mut sel = ChatTranscriptSelection::new();
        sel.register_region(2, "AI reply line".into());
        sel.register_region(0, "User prompt".into());
        sel.register_region(1, "Thinking...".into());
        sel.anchor_id = Some(2);
        sel.end_id = Some(0);
        assert_eq!(
            sel.selected_text().as_deref(),
            Some("User prompt\n\nThinking...\n\nAI reply line")
        );
    }
}
