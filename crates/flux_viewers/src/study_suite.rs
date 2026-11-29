use anyhow::{anyhow, Result};
use flate2::read::ZlibDecoder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::Command;

// =============================================================================
// 1. Native PDF Reader & Page Extractor (Pure Rust, FlateDecode + Tj/TJ)
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfPage {
    pub page_number: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfDocument {
    pub title: String,
    pub page_count: usize,
    pub pages: Vec<PdfPage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSearchMatch {
    pub page_number: usize,
    pub snippet: String,
}

/// Extracts readable text page-by-page from a PDF file using pure Rust (supports
/// uncompressed and `/FlateDecode` content streams, literal strings `(...)`, and hex strings `<...>`).
pub fn extract_pdf_document(path: &Path) -> Result<PdfDocument> {
    let bytes = fs::read(path)?;
    if !bytes.starts_with(b"%PDF") && !bytes.windows(4).any(|w| w == b"%PDF") {
        return Err(anyhow!("Not a valid PDF file: {}", path.display()));
    }

    let mut title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Document")
        .to_string();

    // Extract optional /Title (...) from PDF info dictionary
    if let Some(pos) = find_bytes(&bytes, b"/Title") {
        let slice = &bytes[pos + 6..(pos + 220).min(bytes.len())];
        if let Some(parsed) = extract_first_pdf_literal(slice) {
            if !parsed.trim().is_empty() {
                title = parsed.trim().to_string();
            }
        }
    }

    let mut pages: Vec<PdfPage> = Vec::new();
    let mut cursor = 0usize;
    while let Some(s_off) = find_bytes(&bytes[cursor..], b"stream") {
        let stream_kw = cursor + s_off;
        // Check header just before `stream` to see if it's FlateDecode or image/XObject
        let hdr_start = stream_kw.saturating_sub(320);
        let hdr = String::from_utf8_lossy(&bytes[hdr_start..stream_kw]);
        let is_image = hdr.contains("/Subtype /Image") || hdr.contains("/Subtype/Image");
        let is_flate = hdr.contains("/FlateDecode");

        let mut data_start = stream_kw + 6;
        if data_start < bytes.len() && bytes[data_start] == b'\r' {
            data_start += 1;
        }
        if data_start < bytes.len() && bytes[data_start] == b'\n' {
            data_start += 1;
        }
        let Some(end_rel) = find_bytes(&bytes[data_start..], b"endstream") else {
            break;
        };
        let data_end = data_start + end_rel;
        cursor = data_end + 9;

        if is_image {
            continue;
        }

        let raw_stream = &bytes[data_start..data_end];
        let decoded: Vec<u8> = if is_flate {
            let mut z = ZlibDecoder::new(raw_stream);
            let mut out = Vec::new();
            if z.read_to_end(&mut out).is_ok() {
                out
            } else {
                // Retry trimmed trailing whitespace/newlines
                let trimmed = trim_ascii_end(raw_stream);
                let mut z2 = ZlibDecoder::new(trimmed);
                let mut out2 = Vec::new();
                if z2.read_to_end(&mut out2).is_ok() {
                    out2
                } else {
                    continue;
                }
            }
        } else {
            raw_stream.to_vec()
        };

        let text = extract_text_operators_from_pdf_stream(&decoded);
        let cleaned = clean_extracted_text(&text);
        if cleaned.len() >= 2 {
            pages.push(PdfPage {
                page_number: pages.len() + 1,
                text: cleaned,
            });
        }
    }

    if pages.is_empty() {
        // Fallback: scan printable PDF text literals directly if streams were non-standard
        let fallback = clean_extracted_text(&extract_text_operators_from_pdf_stream(&bytes));
        pages.push(PdfPage {
            page_number: 1,
            text: if fallback.is_empty() {
                "(Scanned or image-only PDF — no embedded text layer detected)".to_string()
            } else {
                fallback
            },
        });
    }

    Ok(PdfDocument {
        title,
        page_count: pages.len(),
        pages,
    })
}

pub fn search_pdf_document(doc: &PdfDocument, query: &str) -> Vec<PdfSearchMatch> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for page in &doc.pages {
        let lower = page.text.to_ascii_lowercase();
        if let Some(idx) = lower.find(&q) {
            let start = idx.saturating_sub(60);
            let end = (idx + q.len() + 90).min(page.text.len());
            let mut s = start;
            while s > 0 && !page.text.is_char_boundary(s) {
                s -= 1;
            }
            let mut e = end;
            while e < page.text.len() && !page.text.is_char_boundary(e) {
                e += 1;
            }
            let snippet = page.text[s..e].replace('\n', " ").trim().to_string();
            hits.push(PdfSearchMatch {
                page_number: page.page_number,
                snippet,
            });
        }
    }
    hits
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn trim_ascii_end(b: &[u8]) -> &[u8] {
    let mut end = b.len();
    while end > 0 && matches!(b[end - 1], b' ' | b'\r' | b'\n' | b'\t') {
        end -= 1;
    }
    &b[..end]
}

fn extract_first_pdf_literal(slice: &[u8]) -> Option<String> {
    let start = slice.iter().position(|&c| c == b'(')?;
    let (s, _) = parse_pdf_literal_string(slice, start);
    Some(s)
}

fn parse_pdf_literal_string(data: &[u8], start: usize) -> (String, usize) {
    let mut out = String::new();
    let mut i = start + 1;
    let mut depth = 1usize;
    while i < data.len() {
        let b = data[i];
        if b == b'\\' && i + 1 < data.len() {
            i += 1;
            match data[i] {
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'(' => out.push('('),
                b')' => out.push(')'),
                b'\\' => out.push('\\'),
                b'\r' | b'\n' => {}
                c if (b'0'..=b'7').contains(&c) => {
                    let mut oct = (c - b'0') as u32;
                    let mut count = 1;
                    while count < 3 && i + 1 < data.len() && (b'0'..=b'7').contains(&data[i + 1]) {
                        i += 1;
                        oct = oct * 8 + (data[i] - b'0') as u32;
                        count += 1;
                    }
                    if let Some(ch) = char::from_u32(oct) {
                        out.push(ch);
                    }
                }
                other => out.push(other as char),
            }
            i += 1;
            continue;
        }
        if b == b'(' {
            depth += 1;
            out.push('(');
        } else if b == b')' {
            depth -= 1;
            if depth == 0 {
                return (out, i + 1);
            }
            out.push(')');
        } else {
            out.push(b as char);
        }
        i += 1;
    }
    (out, i)
}

fn decode_pdf_hex_string(hex_slice: &[u8]) -> String {
    let clean: Vec<u8> = hex_slice
        .iter()
        .copied()
        .filter(|b| b.is_ascii_hexdigit())
        .collect();
    let mut raw = Vec::with_capacity(clean.len() / 2 + 1);
    let mut i = 0;
    while i < clean.len() {
        let hi = hex_nibble(clean[i]);
        let lo = if i + 1 < clean.len() {
            hex_nibble(clean[i + 1])
        } else {
            0
        };
        raw.push((hi << 4) | lo);
        i += 2;
    }
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        let u16s: Vec<u16> = raw[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        raw.into_iter()
            .map(|b| if (0x20..=0x7E).contains(&b) { b as char } else { ' ' })
            .collect()
    }
}

fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}

fn extract_text_operators_from_pdf_stream(data: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let mut in_text_obj = false;
    while i < data.len() {
        // Detect BT / ET blocks
        if i + 2 <= data.len() && &data[i..i + 2] == b"BT" {
            let prev_ok = i == 0 || data[i - 1].is_ascii_whitespace();
            let next_ok = i + 2 == data.len() || data[i + 2].is_ascii_whitespace();
            if prev_ok && next_ok {
                in_text_obj = true;
                i += 2;
                continue;
            }
        }
        if i + 2 <= data.len() && &data[i..i + 2] == b"ET" {
            let prev_ok = i == 0 || data[i - 1].is_ascii_whitespace();
            let next_ok = i + 2 == data.len() || data[i + 2].is_ascii_whitespace();
            if prev_ok && next_ok {
                if in_text_obj && !out.ends_with('\n') {
                    out.push('\n');
                }
                in_text_obj = false;
                i += 2;
                continue;
            }
        }

        if in_text_obj {
            if data[i] == b'(' {
                let (lit, next) = parse_pdf_literal_string(data, i);
                // Check if followed shortly by Tj or ' or "
                let look = &data[next..(next + 24).min(data.len())];
                let look_s = String::from_utf8_lossy(look);
                if look_s.contains("Tj") || look_s.contains('\'') || look_s.contains('"') {
                    out.push_str(&lit);
                    if look_s.contains("T*") || look_s.contains("Td") || look_s.contains("TD") {
                        out.push('\n');
                    }
                }
                i = next;
                continue;
            } else if data[i] == b'[' {
                // Parse TJ array: [(Hello) -20 (World)] TJ
                let mut j = i + 1;
                let mut arr_text = String::new();
                while j < data.len() && data[j] != b']' {
                    if data[j] == b'(' {
                        let (lit, nxt) = parse_pdf_literal_string(data, j);
                        arr_text.push_str(&lit);
                        j = nxt;
                    } else if data[j] == b'<' && j + 1 < data.len() && data[j + 1] != b'<' {
                        if let Some(end_hex) = data[j + 1..].iter().position(|&c| c == b'>') {
                            arr_text.push_str(&decode_pdf_hex_string(&data[j + 1..j + 1 + end_hex]));
                            j = j + 2 + end_hex;
                        } else {
                            j += 1;
                        }
                    } else if data[j] == b'-' {
                        // Large negative kerning implies a space
                        let start_n = j + 1;
                        let mut end_n = start_n;
                        while end_n < data.len() && data[end_n].is_ascii_digit() {
                            end_n += 1;
                        }
                        if let Ok(num) = std::str::from_utf8(&data[start_n..end_n])
                            .unwrap_or("")
                            .parse::<i32>()
                        {
                            if num >= 150 && !arr_text.ends_with(' ') {
                                arr_text.push(' ');
                            }
                        }
                        j = end_n.max(j + 1);
                    } else {
                        j += 1;
                    }
                }
                if j < data.len() && data[j] == b']' {
                    let after = &data[j + 1..(j + 12).min(data.len())];
                    if String::from_utf8_lossy(after).contains("TJ") {
                        out.push_str(&arr_text);
                    }
                    i = j + 1;
                    continue;
                }
            } else if data[i] == b'<' && i + 1 < data.len() && data[i + 1] != b'<' {
                if let Some(end_hex) = data[i + 1..].iter().position(|&c| c == b'>') {
                    let after_pos = i + 2 + end_hex;
                    let after = &data[after_pos..(after_pos + 12).min(data.len())];
                    if String::from_utf8_lossy(after).contains("Tj") {
                        out.push_str(&decode_pdf_hex_string(&data[i + 1..i + 1 + end_hex]));
                    }
                    i = after_pos;
                    continue;
                }
            } else if i + 2 <= data.len()
                && (&data[i..i + 2] == b"T*" || &data[i..i + 2] == b"Td" || &data[i..i + 2] == b"TD")
            {
                if !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
                i += 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn clean_extracted_text(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let collapsed: String = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !collapsed.is_empty() {
            lines.push(collapsed);
        }
    }
    lines.join("\n")
}

// =============================================================================
// 2. Structured Word (.docx), Excel (.xlsx) & PowerPoint (.pptx) Readers
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocxBlock {
    Heading { level: u8, text: String },
    Bullet(String),
    Paragraph(String),
    Table(Vec<Vec<String>>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxDocument {
    pub title: String,
    pub blocks: Vec<DocxBlock>,
    pub plain_text: String,
}

/// Parses `.docx` (`word/document.xml`) preserving headings, bullet items, tables, and paragraphs.
pub fn extract_docx_structured(path: &Path) -> Result<DocxDocument> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut doc_xml = String::new();
    archive.by_name("word/document.xml")?.read_to_string(&mut doc_xml)?;

    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Document")
        .to_string();

    let mut blocks: Vec<DocxBlock> = Vec::new();
    let mut plain_lines: Vec<String> = Vec::new();

    // Split top-level tables vs paragraphs while preserving document order
    let mut rest = doc_xml.as_str();
    while !rest.is_empty() {
        let next_tbl = rest.find("<w:tbl");
        let next_p = rest.find("<w:p");
        match (next_tbl, next_p) {
            (Some(ti), Some(pi)) if ti < pi => {
                if let Some(end_tbl) = rest[ti..].find("</w:tbl>") {
                    let tbl_chunk = &rest[ti..ti + end_tbl + 8];
                    let rows = parse_docx_table_xml(tbl_chunk);
                    if !rows.is_empty() {
                        for r in &rows {
                            plain_lines.push(r.join(" | "));
                        }
                        blocks.push(DocxBlock::Table(rows));
                    }
                    rest = &rest[ti + end_tbl + 8..];
                } else {
                    break;
                }
            }
            (_, Some(pi)) => {
                let after = &rest[pi..];
                // Ensure tag is `<w:p>` or `<w:p ` (not `<w:pPr>`)
                let next_ch = after.as_bytes().get(4).copied().unwrap_or(b' ');
                if next_ch != b'>' && next_ch != b' ' {
                    rest = &rest[pi + 4..];
                    continue;
                }
                if let Some(end_p) = after.find("</w:p>") {
                    let p_chunk = &after[..end_p + 6];
                    let txt = extract_xml_tag_texts(p_chunk, "w:t");
                    let clean = txt.trim().to_string();
                    if !clean.is_empty() {
                        plain_lines.push(clean.clone());
                        if p_chunk.contains("Heading1") || p_chunk.contains("Title") {
                            blocks.push(DocxBlock::Heading { level: 1, text: clean });
                        } else if p_chunk.contains("Heading2") {
                            blocks.push(DocxBlock::Heading { level: 2, text: clean });
                        } else if p_chunk.contains("Heading3") {
                            blocks.push(DocxBlock::Heading { level: 3, text: clean });
                        } else if p_chunk.contains("<w:numPr") {
                            blocks.push(DocxBlock::Bullet(clean));
                        } else {
                            blocks.push(DocxBlock::Paragraph(clean));
                        }
                    }
                    rest = &after[end_p + 6..];
                } else {
                    break;
                }
            }
            (Some(ti), None) => {
                if let Some(end_tbl) = rest[ti..].find("</w:tbl>") {
                    let tbl_chunk = &rest[ti..ti + end_tbl + 8];
                    let rows = parse_docx_table_xml(tbl_chunk);
                    if !rows.is_empty() {
                        for r in &rows {
                            plain_lines.push(r.join(" | "));
                        }
                        blocks.push(DocxBlock::Table(rows));
                    }
                    rest = &rest[ti + end_tbl + 8..];
                } else {
                    break;
                }
            }
            (None, None) => break,
        }
    }

    Ok(DocxDocument {
        title,
        blocks,
        plain_text: plain_lines.join("\n"),
    })
}

fn parse_docx_table_xml(tbl_xml: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for tr in tbl_xml.split("<w:tr").skip(1) {
        let Some(end_tr) = tr.find("</w:tr>") else {
            continue;
        };
        let row_body = &tr[..end_tr];
        let mut cells = Vec::new();
        for tc in row_body.split("<w:tc").skip(1) {
            let Some(end_tc) = tc.find("</w:tc>") else {
                continue;
            };
            cells.push(extract_xml_tag_texts(&tc[..end_tc], "w:t").trim().to_string());
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
    }
    rows
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxSheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxWorkbook {
    pub title: String,
    pub sheets: Vec<XlsxSheet>,
}

/// Pure-Rust Excel `.xlsx` multi-sheet reader (`xl/workbook.xml`, `xl/sharedStrings.xml`, `xl/worksheets/sheet*.xml`).
pub fn extract_xlsx_workbook(path: &Path) -> Result<XlsxWorkbook> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;

    // 1. Read shared strings
    let mut shared_strings: Vec<String> = Vec::new();
    if let Ok(mut ss_file) = archive.by_name("xl/sharedStrings.xml") {
        let mut xml = String::new();
        let _ = ss_file.read_to_string(&mut xml);
        for si in xml.split("<si").skip(1) {
            if let Some(end) = si.find("</si>") {
                shared_strings.push(extract_xml_tag_texts(&si[..end], "t"));
            }
        }
    }

    // 2. Read sheet names from workbook.xml
    let mut sheet_names: Vec<String> = Vec::new();
    if let Ok(mut wb_file) = archive.by_name("xl/workbook.xml") {
        let mut xml = String::new();
        let _ = wb_file.read_to_string(&mut xml);
        let re_name = Regex::new(r#"<sheet[^>]*\bname="([^"]+)""#).unwrap();
        for cap in re_name.captures_iter(&xml) {
            sheet_names.push(xml_unescape(&cap[1]));
        }
    }

    // 3. Collect all worksheet XML paths sorted numerically
    let mut sheet_paths: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().to_string();
            if name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml") {
                let num = name
                    .trim_start_matches("xl/worksheets/sheet")
                    .trim_end_matches(".xml")
                    .parse::<usize>()
                    .unwrap_or(i + 1);
                sheet_paths.push((num, name));
            }
        }
    }
    sheet_paths.sort_by_key(|(n, _)| *n);

    let re_cell = Regex::new(r#"(?s)<c\b([^>]*)>(.*?)</c>"#).unwrap();
    let re_val = Regex::new(r#"(?s)<v>(.*?)</v>"#).unwrap();
    let re_ref = Regex::new(r#"\br="([A-Z]+)\d+""#).unwrap();

    let mut sheets = Vec::new();
    for (idx, (_num, spath)) in sheet_paths.into_iter().enumerate() {
        let mut xml = String::new();
        if let Ok(mut sf) = archive.by_name(&spath) {
            let _ = sf.read_to_string(&mut xml);
        }
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row_chunk in xml.split("<row ").skip(1) {
            let Some(end_row) = row_chunk.find("</row>") else {
                continue;
            };
            let body = &row_chunk[..end_row];
            let mut row_map: HashMap<usize, String> = HashMap::new();
            let mut max_col = 0usize;
            for cap in re_cell.captures_iter(body) {
                let attrs = &cap[1];
                let inner = &cap[2];
                let col_idx = re_ref
                    .captures(attrs)
                    .map(|c| excel_col_to_index(&c[1]))
                    .unwrap_or(row_map.len());
                max_col = max_col.max(col_idx);
                let cell_val = if attrs.contains(r#"t="s""#) {
                    re_val
                        .captures(inner)
                        .and_then(|c| c[1].trim().parse::<usize>().ok())
                        .and_then(|i| shared_strings.get(i).cloned())
                        .unwrap_or_default()
                } else if attrs.contains(r#"t="inlineStr""#) {
                    extract_xml_tag_texts(inner, "t")
                } else {
                    re_val
                        .captures(inner)
                        .map(|c| xml_unescape(c[1].trim()))
                        .unwrap_or_default()
                };
                row_map.insert(col_idx, cell_val);
            }
            if !row_map.is_empty() {
                let mut row_vec = vec![String::new(); max_col + 1];
                for (c, v) in row_map {
                    row_vec[c] = v;
                }
                rows.push(row_vec);
            }
        }
        let name = sheet_names
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("Sheet{}", idx + 1));
        sheets.push(XlsxSheet { name, rows });
    }

    Ok(XlsxWorkbook {
        title: path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Workbook")
            .to_string(),
        sheets,
    })
}

fn excel_col_to_index(col: &str) -> usize {
    let mut acc = 0usize;
    for b in col.bytes() {
        if b.is_ascii_uppercase() {
            acc = acc * 26 + ((b - b'A') as usize + 1);
        }
    }
    acc.saturating_sub(1)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxSlide {
    pub slide_number: usize,
    pub title: String,
    pub body_lines: Vec<String>,
    pub speaker_notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxDeck {
    pub title: String,
    pub slides: Vec<PptxSlide>,
}

/// Pure-Rust PowerPoint `.pptx` slide & speaker-notes reader (`ppt/slides/slide*.xml` + `ppt/notesSlides/notesSlide*.xml`).
pub fn extract_pptx_deck(path: &Path) -> Result<PptxDeck> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;

    let mut slide_entries: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().to_string();
            if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                let num = name
                    .trim_start_matches("ppt/slides/slide")
                    .trim_end_matches(".xml")
                    .parse::<usize>()
                    .unwrap_or(i + 1);
                slide_entries.push((num, name));
            }
        }
    }
    slide_entries.sort_by_key(|(n, _)| *n);

    let mut slides = Vec::new();
    for (num, spath) in slide_entries {
        let mut s_xml = String::new();
        if let Ok(mut f) = archive.by_name(&spath) {
            let _ = f.read_to_string(&mut s_xml);
        }
        let mut paragraphs: Vec<String> = Vec::new();
        for p in s_xml.split("<a:p").skip(1) {
            if let Some(end_p) = p.find("</a:p>") {
                let txt = extract_xml_tag_texts(&p[..end_p], "a:t").trim().to_string();
                if !txt.is_empty() {
                    paragraphs.push(txt);
                }
            }
        }
        let notes_path = format!("ppt/notesSlides/notesSlide{num}.xml");
        let mut speaker_notes = String::new();
        if let Ok(mut nf) = archive.by_name(&notes_path) {
            let mut n_xml = String::new();
            let _ = nf.read_to_string(&mut n_xml);
            let mut n_lines = Vec::new();
            for p in n_xml.split("<a:p").skip(1) {
                if let Some(end_p) = p.find("</a:p>") {
                    let txt = extract_xml_tag_texts(&p[..end_p], "a:t").trim().to_string();
                    if !txt.is_empty() {
                        n_lines.push(txt);
                    }
                }
            }
            speaker_notes = n_lines.join("\n");
        }
        let slide_title = paragraphs
            .first()
            .cloned()
            .unwrap_or_else(|| format!("Slide {num}"));
        let body_lines = if paragraphs.len() > 1 {
            paragraphs[1..].to_vec()
        } else {
            Vec::new()
        };
        slides.push(PptxSlide {
            slide_number: num,
            title: slide_title,
            body_lines,
            speaker_notes,
        });
    }

    Ok(PptxDeck {
        title: path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Presentation")
            .to_string(),
        slides,
    })
}

/// Extracts any supported study document (`.pdf`, `.docx`, `.xlsx`, `.pptx`, `.md`, `.flux`, `.txt`)
/// into `(title, Vec<(section_label, section_text)>)` for AI `@doc` context and Multi-Doc RAG.
pub fn extract_any_study_document(path: &Path) -> Result<(String, Vec<(String, String)>)> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => {
            let doc = extract_pdf_document(path)?;
            let sections = doc
                .pages
                .into_iter()
                .map(|p| (format!("Page {}", p.page_number), p.text))
                .collect();
            Ok((doc.title, sections))
        }
        "docx" => {
            let doc = extract_docx_structured(path)?;
            let mut sections = Vec::new();
            let mut cur_heading = "Section 1".to_string();
            let mut cur_buf = Vec::new();
            for blk in &doc.blocks {
                match blk {
                    DocxBlock::Heading { text, .. } => {
                        if !cur_buf.is_empty() {
                            sections.push((cur_heading.clone(), cur_buf.join("\n")));
                            cur_buf.clear();
                        }
                        cur_heading = text.clone();
                    }
                    DocxBlock::Bullet(t) => cur_buf.push(format!("- {t}")),
                    DocxBlock::Paragraph(t) => cur_buf.push(t.clone()),
                    DocxBlock::Table(rows) => {
                        for r in rows {
                            cur_buf.push(r.join(" | "));
                        }
                    }
                }
            }
            if !cur_buf.is_empty() || sections.is_empty() {
                sections.push((cur_heading, cur_buf.join("\n")));
            }
            Ok((doc.title, sections))
        }
        "xlsx" => {
            let wb = extract_xlsx_workbook(path)?;
            let sections = wb
                .sheets
                .into_iter()
                .map(|s| {
                    let body = s
                        .rows
                        .into_iter()
                        .map(|r| r.join(" | "))
                        .collect::<Vec<_>>()
                        .join("\n");
                    (format!("Sheet: {}", s.name), body)
                })
                .collect();
            Ok((wb.title, sections))
        }
        "pptx" => {
            let deck = extract_pptx_deck(path)?;
            let sections = deck
                .slides
                .into_iter()
                .map(|s| {
                    let mut text = format!("{}\n{}", s.title, s.body_lines.join("\n"));
                    if !s.speaker_notes.is_empty() {
                        text.push_str("\n[Notes] ");
                        text.push_str(&s.speaker_notes);
                    }
                    (format!("Slide {}", s.slide_number), text.trim().to_string())
                })
                .collect();
            Ok((deck.title, sections))
        }
        _ => {
            let raw = fs::read_to_string(path)?;
            let title = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Document")
                .to_string();
            // Chunk markdown/text by top headings or every ~1200 chars
            let mut sections = Vec::new();
            let mut cur_sec = "Overview".to_string();
            let mut buf = String::new();
            for line in raw.lines() {
                if let Some(h) = line.strip_prefix("# ").or_else(|| line.strip_prefix("## ")) {
                    if !buf.trim().is_empty() {
                        sections.push((cur_sec.clone(), buf.trim().to_string()));
                        buf.clear();
                    }
                    cur_sec = h.trim().to_string();
                } else {
                    buf.push_str(line);
                    buf.push('\n');
                }
            }
            if !buf.trim().is_empty() || sections.is_empty() {
                sections.push((cur_sec, buf.trim().to_string()));
            }
            Ok((title, sections))
        }
    }
}

fn extract_xml_tag_texts(xml: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::new();
    let mut rest = xml;
    while let Some(pos) = rest.find(&open) {
        let after = &rest[pos + open.len()..];
        let next_b = after.as_bytes().first().copied().unwrap_or(b' ');
        if next_b != b'>' && next_b != b' ' {
            rest = after;
            continue;
        }
        let Some(gt) = after.find('>') else {
            break;
        };
        let body = &after[gt + 1..];
        let Some(end) = body.find(&close) else {
            break;
        };
        out.push_str(&xml_unescape(&body[..end]));
        rest = &body[end + close.len()..];
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

// =============================================================================
// 3. Pure-Rust Export: Markdown / Flux / AI Thread -> Word (.docx) & PDF (.pdf)
// =============================================================================

/// Exports Markdown / Flux text to a valid, standards-compliant Microsoft Word `.docx` file
/// with headings, bold text, bullet points, tables, and rendered LaTeX math expressions.
pub fn export_markdown_to_docx(markdown: &str, title: &str, out_path: &Path) -> Result<()> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut body_xml = String::new();
    if !title.trim().is_empty() {
        body_xml.push_str(&format!(
            "<w:p><w:pPr><w:pStyle w:val=\"Title\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"36\"/></w:rPr><w:t>{}</w:t></w:r></w:p>",
            xml_escape(title.trim())
        ));
    }

    let lines: Vec<&str> = markdown.lines().collect();
    let mut i = 0usize;
    let mut in_code = false;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            i += 1;
            continue;
        }
        if in_code {
            body_xml.push_str(&format!(
                "<w:p><w:r><w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/><w:sz w:val=\"19\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                xml_escape(line)
            ));
            i += 1;
            continue;
        }
        // Markdown table block
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            let mut tbl_rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() {
                let tl = lines[i].trim();
                if !(tl.starts_with('|') && tl.ends_with('|')) {
                    break;
                }
                let is_sep = tl
                    .trim_matches('|')
                    .split('|')
                    .all(|c| c.trim().chars().all(|ch| ch == '-' || ch == ':' || ch == ' '));
                if !is_sep {
                    let cells: Vec<String> = tl
                        .trim_matches('|')
                        .split('|')
                        .map(|c| prettify_inline_math(c.trim()))
                        .collect();
                    tbl_rows.push(cells);
                }
                i += 1;
            }
            if !tbl_rows.is_empty() {
                body_xml.push_str("<w:tbl><w:tblPr><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:color=\"CCCCCC\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:color=\"CCCCCC\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:color=\"E0E0E0\"/></w:tblBorders></w:tblPr>");
                for (ridx, row) in tbl_rows.iter().enumerate() {
                    body_xml.push_str("<w:tr>");
                    for cell in row {
                        let bold = if ridx == 0 { "<w:b/>" } else { "" };
                        body_xml.push_str(&format!(
                            "<w:tc><w:p><w:r><w:rPr>{bold}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>",
                            xml_escape(cell)
                        ));
                    }
                    body_xml.push_str("</w:tr>");
                }
                body_xml.push_str("</w:tbl>");
            }
            continue;
        }

        if let Some(h) = trimmed.strip_prefix("### ") {
            let t = prettify_inline_math(h.trim());
            body_xml.push_str(&format!(
                "<w:p><w:pPr><w:pStyle w:val=\"Heading3\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"24\"/></w:rPr><w:t>{}</w:t></w:r></w:p>",
                xml_escape(&t)
            ));
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            let t = prettify_inline_math(h.trim());
            body_xml.push_str(&format!(
                "<w:p><w:pPr><w:pStyle w:val=\"Heading2\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"28\"/></w:rPr><w:t>{}</w:t></w:r></w:p>",
                xml_escape(&t)
            ));
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            let t = prettify_inline_math(h.trim());
            body_xml.push_str(&format!(
                "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>{}</w:t></w:r></w:p>",
                xml_escape(&t)
            ));
        } else if let Some(b) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            let t = prettify_inline_math(b.trim());
            body_xml.push_str(&format!(
                "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr>{}</w:p>",
                markdown_runs_to_docx_xml(&format!("• {t}"))
            ));
        } else if !trimmed.is_empty() {
            let t = prettify_inline_math(trimmed);
            body_xml.push_str(&format!("<w:p>{}</w:p>", markdown_runs_to_docx_xml(&t)));
        }
        i += 1;
    }

    let document_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>{body_xml}<w:sectPr/></w:body>
</w:document>"#
    );

    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    let file = File::create(out_path)?;
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zw.start_file("[Content_Types].xml", opts)?;
    zw.write_all(content_types.as_bytes())?;
    zw.start_file("_rels/.rels", opts)?;
    zw.write_all(root_rels.as_bytes())?;
    zw.start_file("word/document.xml", opts)?;
    zw.write_all(document_xml.as_bytes())?;
    zw.finish()?;
    Ok(())
}

fn markdown_runs_to_docx_xml(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(start) = rest.find("**") {
        if start > 0 {
            out.push_str(&format!(
                "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                xml_escape(&rest[..start])
            ));
        }
        let after = &rest[start + 2..];
        if let Some(end) = after.find("**") {
            out.push_str(&format!(
                "<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                xml_escape(&after[..end])
            ));
            rest = &after[end + 2..];
        } else {
            out.push_str(&format!(
                "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                xml_escape(&rest[start..])
            ));
            rest = "";
            break;
        }
    }
    if !rest.is_empty() {
        out.push_str(&format!(
            "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
            xml_escape(rest)
        ));
    }
    out
}

/// Exports Markdown / Flux text to a real, multi-page valid PDF 1.4 file (pure Rust, zero external tools).
pub fn export_markdown_to_pdf(markdown: &str, title: &str, out_path: &Path) -> Result<()> {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }

    // Build styled logical lines: (font_code, font_size, text)
    // F1 = Helvetica, F2 = Helvetica-Bold, F3 = Courier
    let mut styled: Vec<(&str, u16, String)> = Vec::new();
    if !title.trim().is_empty() {
        styled.push(("F2", 16, sanitize_pdf_ascii(title.trim())));
        styled.push(("F1", 10, String::new()));
    }
    let mut in_code = false;
    for raw_line in markdown.lines() {
        let tr = raw_line.trim();
        if tr.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            for wrapped in wrap_chars(raw_line, 78) {
                styled.push(("F3", 9, sanitize_pdf_ascii(&wrapped)));
            }
            continue;
        }
        let (font, size, text, width) = if let Some(h) = tr.strip_prefix("# ") {
            ("F2", 14, prettify_inline_math(h), 64)
        } else if let Some(h) = tr.strip_prefix("## ") {
            ("F2", 12, prettify_inline_math(h), 72)
        } else if let Some(h) = tr.strip_prefix("### ") {
            ("F2", 11, prettify_inline_math(h), 76)
        } else if let Some(b) = tr.strip_prefix("- ").or_else(|| tr.strip_prefix("* ")) {
            ("F1", 10, format!("* {}", prettify_inline_math(b)), 84)
        } else if tr.is_empty() {
            styled.push(("F1", 10, String::new()));
            continue;
        } else {
            ("F1", 10, prettify_inline_math(tr).replace("**", ""), 86)
        };
        for wrapped in wrap_chars(&text, width) {
            styled.push((font, size, sanitize_pdf_ascii(&wrapped)));
        }
    }

    // Paginate lines (46 lines per A4 page)
    const LINES_PER_PAGE: usize = 46;
    let chunks: Vec<&[(&str, u16, String)]> = if styled.is_empty() {
        vec![&[]]
    } else {
        styled.chunks(LINES_PER_PAGE).collect()
    };

    // Assemble PDF objects:
    // 1: Catalog, 2: Pages, 3: F1 Helvetica, 4: F2 Helvetica-Bold, 5: F3 Courier
    // Then for each page i: (6 + 2*i) = Page obj, (7 + 2*i) = Content stream obj
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let page_count = chunks.len();
    let kids: String = (0..page_count)
        .map(|i| format!("{} 0 R", 6 + i * 2))
        .collect::<Vec<_>>()
        .join(" ");

    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(format!("<< /Type /Pages /Kids [ {kids} ] /Count {page_count} >>").into_bytes());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_vec());

    for (pidx, page_lines) in chunks.iter().enumerate() {
        let content_obj_num = 7 + pidx * 2;
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> /Contents {content_obj_num} 0 R >>"
            )
            .into_bytes(),
        );
        let mut stream = String::from("BT\n");
        let mut y: i32 = 792;
        for (font, size, line) in *page_lines {
            let esc = pdf_escape_literal(line);
            stream.push_str(&format!("/{font} {size} Tf 1 0 0 1 50 {y} Tm ({esc}) Tj\n"));
            y -= (*size as i32) + 5;
        }
        let footer = format!("Nakroth Document Export — Page {} / {}", pidx + 1, page_count);
        stream.push_str(&format!(
            "/F1 8 Tf 1 0 0 1 50 30 Tm ({}) Tj\nET\n",
            pdf_escape_literal(&footer)
        ));
        let content_obj = format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        );
        objects.push(content_obj.into_bytes());
    }

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets: Vec<usize> = vec![0];
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        pdf.extend_from_slice(obj);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", offsets.len()).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    fs::write(out_path, pdf)?;
    Ok(())
}

fn wrap_chars(s: &str, max_w: usize) -> Vec<String> {
    if s.chars().count() <= max_w {
        return vec![s.to_string()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > max_w {
            out.push(cur);
            cur = word.to_string();
        } else {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn pdf_escape_literal(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

fn sanitize_pdf_ascii(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '—' | '–' => '-',
            '•' => '*',
            '“' | '”' => '"',
            '‘' | '’' => '\'',
            '×' => 'x',
            '÷' => '/',
            '≤' => '<',
            '≥' => '>',
            '≠' => '!',
            c if c.is_ascii() && (c as u8) >= 0x20 => c,
            _ => ' ',
        })
        .collect()
}

// =============================================================================
// 4. Academic & Writing Toolkit (#13): Stats, Citations, Templates
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentStats {
    pub words: usize,
    pub chars: usize,
    pub chars_no_spaces: usize,
    pub lines: usize,
    pub estimated_pages: usize,
    pub reading_minutes: usize,
}

pub fn compute_document_stats(text: &str) -> DocumentStats {
    let words = text.split_whitespace().count();
    let chars = text.chars().count();
    let chars_no_spaces = text.chars().filter(|c| !c.is_whitespace()).count();
    let lines = text.lines().count().max(1);
    let estimated_pages = if words == 0 { 0 } else { words.div_ceil(250) };
    let reading_minutes = if words == 0 { 0 } else { words.div_ceil(200) };
    DocumentStats {
        words,
        chars,
        chars_no_spaces,
        lines,
        estimated_pages,
        reading_minutes,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CitationStyle {
    Apa7,
    Ieee,
    Mla9,
    Chicago,
}

impl CitationStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Apa7 => "APA 7",
            Self::Ieee => "IEEE",
            Self::Mla9 => "MLA 9",
            Self::Chicago => "Chicago",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationInput {
    pub authors: String,
    pub year: String,
    pub title: String,
    pub venue: String,
    pub doi_or_url: String,
}

pub fn format_citation(c: &CitationInput, style: CitationStyle) -> String {
    let authors = if c.authors.trim().is_empty() { "Anon." } else { c.authors.trim() };
    let year = if c.year.trim().is_empty() { "n.d." } else { c.year.trim() };
    let title = c.title.trim();
    let venue = c.venue.trim();
    let link = c.doi_or_url.trim();
    let link_fmt = if link.is_empty() {
        String::new()
    } else if link.starts_with("10.") {
        format!(" https://doi.org/{link}")
    } else {
        format!(" {link}")
    };

    match style {
        CitationStyle::Apa7 => {
            if venue.is_empty() {
                format!("{authors} ({year}). *{title}*.{link_fmt}")
            } else {
                format!("{authors} ({year}). {title}. *{venue}*.{link_fmt}")
            }
        }
        CitationStyle::Ieee => {
            if venue.is_empty() {
                format!("[1] {authors}, \"{title},\" {year}.{link_fmt}")
            } else {
                format!("[1] {authors}, \"{title},\" *{venue}*, {year}.{link_fmt}")
            }
        }
        CitationStyle::Mla9 => {
            if venue.is_empty() {
                format!("{authors}. \"{title}.\" {year}.{link_fmt}")
            } else {
                format!("{authors}. \"{title}.\" *{venue}*, {year}.{link_fmt}")
            }
        }
        CitationStyle::Chicago => {
            if venue.is_empty() {
                format!("{authors}. {year}. \"{title}.\"{link_fmt}")
            } else {
                format!("{authors}. {year}. \"{title}.\" *{venue}*.{link_fmt}")
            }
        }
    }
}

/// Parses quick single-line citation input (`Author | Year | Title | Venue | DOI/URL` or bare URL/DOI).
pub fn parse_quick_citation_input(raw: &str) -> CitationInput {
    let trimmed = raw.trim();
    if trimmed.contains('|') {
        let parts: Vec<&str> = trimmed.split('|').map(str::trim).collect();
        return CitationInput {
            authors: parts.first().copied().unwrap_or("").to_string(),
            year: parts.get(1).copied().unwrap_or("2026").to_string(),
            title: parts.get(2).copied().unwrap_or("Untitled Work").to_string(),
            venue: parts.get(3).copied().unwrap_or("").to_string(),
            doi_or_url: parts.get(4).copied().unwrap_or("").to_string(),
        };
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with("10.") {
        return CitationInput {
            authors: "Author".to_string(),
            year: "2026".to_string(),
            title: "Referenced Source".to_string(),
            venue: "Online Resource".to_string(),
            doi_or_url: trimmed.to_string(),
        };
    }
    CitationInput {
        authors: "Author".to_string(),
        year: "2026".to_string(),
        title: if trimmed.is_empty() {
            "Untitled Reference".to_string()
        } else {
            trimmed.to_string()
        },
        venue: String::new(),
        doi_or_url: String::new(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudyTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub markdown: &'static str,
}

pub fn builtin_study_templates() -> Vec<StudyTemplate> {
    vec![
        StudyTemplate {
            id: "makalah",
            name: "Makalah Kuliah",
            filename: "makalah.md",
            markdown: "# Judul Makalah\n\n**Mata Kuliah:** Nama Mata Kuliah  \n**Nama / NIM:** Nama Lengkap (NIM)  \n**Program Studi:** Informatika\n\n## BAB I — Pendahuluan\n### 1.1 Latar Belakang\nJelaskan konteks masalah dan urgensi topik.\n\n### 1.2 Rumusan Masalah\n- Bagaimana cara ...?\n- Apa dampak dari ...?\n\n### 1.3 Tujuan\nMenjelaskan dan menganalisis ...\n\n## BAB II — Pembahasan\n### 2.1 Landasan Teori\nRingkasan teori utama dan rumus relevan: $$E = mc^2$$\n\n### 2.2 Analisis\n| Aspek | Temuan | Keterangan |\n| --- | --- | --- |\n| Kinerja | Baik | Terverifikasi |\n\n## BAB III — Penutup\n### 3.1 Kesimpulan\nTuliskan kesimpulan utama.\n\n## Daftar Pustaka\n- Author (2026). *Judul Referensi*. Penerbit.\n",
        },
        StudyTemplate {
            id: "laporan-praktikum",
            name: "Laporan Praktikum",
            filename: "laporan-praktikum.md",
            markdown: "# Laporan Praktikum — Modul 01\n\n**Nama:** Nama Praktikan  \n**NIM:** 00000000  \n**Tanggal:** 2026\n\n## 1. Tujuan Praktikum\n- Memahami konsep dasar ...\n- Mengimplementasikan ...\n\n## 2. Alat & Bahan\n- Laptop / OS\n- Compiler / Runtime\n\n## 3. Langkah Kerja & Kode\n```rust\nfn main() {\n    println!(\"Praktikum OK\");\n}\n```\n\n## 4. Hasil & Pembahasan\nUraikan output percobaan serta analisis error jika ada.\n\n## 5. Kesimpulan\nRingkasan capaian praktikum.\n",
        },
        StudyTemplate {
            id: "proposal-skripsi",
            name: "Proposal / Skripsi",
            filename: "proposal-skripsi.md",
            markdown: "# Proposal Penelitian Tugas Akhir\n\n## Abstrak\nRingkasan singkat latar belakang, metode, dan hasil yang diharapkan (150–250 kata).\n\n## 1. Pendahuluan\n### 1.1 Latar Belakang\n### 1.2 Batasan Masalah\n### 1.3 Manfaat Penelitian\n\n## 2. Tinjauan Pustaka\n| Peneliti & Tahun | Metode | Hasil Utama | Gap |\n| --- | --- | --- | --- |\n| Peneliti A (2025) | Metode X | Akurasi 91% | Belum real-time |\n\n## 3. Metodologi Penelitian\n```mermaid\nflowchart LR\n  A[Pengumpulan Data] --> B[Perancangan Sistem] --> C[Implementasi] --> D[Evaluasi]\n```\n\n## 4. Jadwal Penelitian\n- Bulan 1: Studi Literatur\n- Bulan 2: Pengembangan\n- Bulan 3: Pengujian & Penulisan\n\n## Daftar Pustaka\n",
        },
        StudyTemplate {
            id: "surat-resmi",
            name: "Surat Resmi",
            filename: "surat-resmi.md",
            markdown: "# SURAT PERMOHONAN\n\n**Nomor:** 001/SR/2026  \n**Lampiran:** -  \n**Perihal:** Permohonan Izin / Kerja Sama\n\nKepada Yth.  \nBapak/Ibu Pimpinan  \nDi Tempat\n\nDengan hormat,\n\nMelalui surat ini saya bermaksud mengajukan permohonan ...\n\nDemikian surat ini kami sampaikan. Atas perhatian dan kerja sama Bapak/Ibu, kami ucapkan terima kasih.\n\nHormat saya,\n\n**Nama Lengkap**\n",
        },
        StudyTemplate {
            id: "cv-resume",
            name: "Resume / CV Modern",
            filename: "resume-cv.md",
            markdown: "# NAMA LENGKAP\nSoftware Engineer · email@domain.com · github.com/username · Kota, Indonesia\n\n## Ringkasan Profesional\nEngineer berpengalaman membangun sistem performa tinggi berbasis Rust, TypeScript, dan AI tooling.\n\n## Pengalaman\n### Software Engineer — Nama Perusahaan (2024 – Sekarang)\n- Membangun arsitektur backend/desktop dengan performa sub-10ms.\n- Mengotomatisasi pipeline CI/CD 3-OS.\n\n## Pendidikan\n### S1 Informatika — Nama Universitas (2022 – 2026)\n\n## Keahlian Teknis\n- **Bahasa:** Rust, TypeScript, Python, SQL\n- **Tools:** Git, Docker, Linux, CI/CD\n",
        },
    ]
}

// =============================================================================
// 5. Web Article & YouTube Link Clipper (#15)
// =============================================================================

/// Converts raw HTML into clean study-ready Markdown (strips scripts, styles, nav, footer).
pub fn html_to_clean_markdown(html: &str, source_url: &str) -> String {
    let re_strip = Regex::new(r"(?is)<(script|style|noscript|svg|nav|footer|aside)\b[^>]*>.*?</(script|style|noscript|svg|nav|footer|aside)>").unwrap();
    let cleaned = re_strip.replace_all(html, " ");

    let re_title = Regex::new(r"(?is)<title[^>]*>(.*?)</title>").unwrap();
    let page_title = re_title
        .captures(&cleaned)
        .map(|c| xml_unescape(c[1].trim()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| source_url.to_string());

    let mut md = format!("# {page_title}\n> Source: {source_url}\n\n");

    let re_h1 = Regex::new(r"(?is)<h1[^>]*>(.*?)</h1>").unwrap();
    let re_h2 = Regex::new(r"(?is)<h2[^>]*>(.*?)</h2>").unwrap();
    let re_h3 = Regex::new(r"(?is)<h3[^>]*>(.*?)</h3>").unwrap();
    let re_li = Regex::new(r"(?is)<li[^>]*>(.*?)</li>").unwrap();
    let re_p = Regex::new(r"(?is)<p[^>]*>(.*?)</p>").unwrap();
    let re_tags = Regex::new(r"(?is)<[^>]+>").unwrap();

    let s = re_h1.replace_all(&cleaned, "\n# $1\n");
    let s = re_h2.replace_all(&s, "\n## $1\n");
    let s = re_h3.replace_all(&s, "\n### $1\n");
    let s = re_li.replace_all(&s, "\n- $1");
    let s = re_p.replace_all(&s, "\n$1\n");
    let s = re_tags.replace_all(&s, " ");
    let s = xml_unescape(&s).replace("&nbsp;", " ");

    for line in s.lines() {
        let collapsed: String = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.len() >= 3 {
            md.push_str(&collapsed);
            md.push('\n');
        }
    }
    md
}

pub fn is_youtube_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("youtube.com/watch")
        || lower.contains("youtu.be/")
        || lower.contains("youtube.com/shorts/")
}

fn silent_command(bin: &str) -> Command {
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Clips a web article, arXiv page, or YouTube URL into clean Markdown for notes or AI context.
pub fn clip_url_to_markdown(url: &str) -> Result<String> {
    let target = url.trim();
    if !(target.starts_with("http://") || target.starts_with("https://")) {
        return Err(anyhow!("URL must start with http:// or https://"));
    }

    if is_youtube_url(target) {
        // Prefer `yt-dlp` subtitle/transcript fetch if available
        let tmp_dir = std::env::temp_dir().join("nakroth-yt-clip");
        let _ = fs::create_dir_all(&tmp_dir);
        let tpl = tmp_dir.join("clip_%(id)s.%(ext)s");
        if let Ok(out) = silent_command("yt-dlp")
            .args([
                "--skip-download",
                "--write-auto-sub",
                "--write-sub",
                "--sub-lang",
                "id,en",
                "--sub-format",
                "vtt",
                "--print",
                "title",
                "-o",
                &tpl.display().to_string(),
                target,
            ])
            .output()
        {
            if out.status.success() {
                let title = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or("YouTube Video")
                    .trim()
                    .to_string();
                let mut transcript = String::new();
                if let Ok(rd) = fs::read_dir(&tmp_dir) {
                    for ent in rd.flatten() {
                        let p = ent.path();
                        if p.extension().and_then(|e| e.to_str()) == Some("vtt") {
                            if let Ok(raw_vtt) = fs::read_to_string(&p) {
                                transcript = clean_vtt_transcript(&raw_vtt);
                            }
                            let _ = fs::remove_file(&p);
                        }
                    }
                }
                if !transcript.is_empty() {
                    return Ok(format!(
                        "# {title}\n> YouTube: {target}\n\n## Transcript\n\n{transcript}\n"
                    ));
                }
            }
        }
    }

    // Standard HTTP fetch via system `curl` (TLS-enabled out of the box on Windows/macOS/Linux)
    let out = silent_command("curl")
        .args(["-sSL", "--max-time", "15", "-A", "NakrothStudyClipper/1.1.4", target])
        .output()
        .map_err(|e| anyhow!("Failed to run curl: {e}"))?;
    if !out.status.success() {
        return Err(anyhow!(
            "Failed to fetch URL (exit {:?})",
            out.status.code()
        ));
    }
    let html = String::from_utf8_lossy(&out.stdout);
    Ok(html_to_clean_markdown(&html, target))
}

fn clean_vtt_transcript(vtt: &str) -> String {
    let re_tags = Regex::new(r"<[^>]+>").unwrap();
    let mut lines: Vec<String> = Vec::new();
    for line in vtt.lines() {
        let tr = line.trim();
        if tr.is_empty()
            || tr.starts_with("WEBVTT")
            || tr.starts_with("Kind:")
            || tr.starts_with("Language:")
            || tr.contains("-->")
        {
            continue;
        }
        let clean = xml_unescape(&re_tags.replace_all(tr, "")).trim().to_string();
        if !clean.is_empty() && lines.last().map(|l| l != &clean).unwrap_or(true) {
            lines.push(clean);
        }
    }
    lines.join(" ")
}

// =============================================================================
// 6. LaTeX Math Pretty Renderer (#16)
// =============================================================================

/// Renders LaTeX math expressions into clean Unicode mathematical typography for
/// GPUI preview and `.docx`/`.pdf` document export.
pub fn render_latex_math_pretty(expr: &str) -> String {
    let mut s = expr.trim().trim_matches('$').trim().to_string();

    // Handle \frac{a}{b} -> (a)/(b)
    let re_frac = Regex::new(r"\\frac\{([^{}]+)\}\{([^{}]+)\}").unwrap();
    for _ in 0..4 {
        let next = re_frac.replace_all(&s, "($1)/($2)").into_owned();
        if next == s {
            break;
        }
        s = next;
    }
    // Handle \sqrt{x} -> √(x)
    let re_sqrt = Regex::new(r"\\sqrt\{([^{}]+)\}").unwrap();
    s = re_sqrt.replace_all(&s, "√($1)").into_owned();

    let replacements = [
        (r"\alpha", "α"),
        (r"\beta", "β"),
        (r"\gamma", "γ"),
        (r"\delta", "δ"),
        (r"\Delta", "Δ"),
        (r"\epsilon", "ε"),
        (r"\theta", "θ"),
        (r"\lambda", "λ"),
        (r"\mu", "μ"),
        (r"\pi", "π"),
        (r"\sigma", "σ"),
        (r"\Sigma", "Σ"),
        (r"\omega", "ω"),
        (r"\Omega", "Ω"),
        (r"\sum", "∑"),
        (r"\prod", "∏"),
        (r"\int", "∫"),
        (r"\infty", "∞"),
        (r"\partial", "∂"),
        (r"\nabla", "∇"),
        (r"\times", "×"),
        (r"\cdot", "·"),
        (r"\div", "÷"),
        (r"\pm", "±"),
        (r"\leq", "≤"),
        (r"\le", "≤"),
        (r"\geq", "≥"),
        (r"\ge", "≥"),
        (r"\neq", "≠"),
        (r"\approx", "≈"),
        (r"\equiv", "≡"),
        (r"\rightarrow", "→"),
        (r"\to", "→"),
        (r"\Rightarrow", "⇒"),
        (r"\in", "∈"),
        (r"\forall", "∀"),
        (r"\exists", "∃"),
    ];
    for (pat, rep) in replacements {
        s = s.replace(pat, rep);
    }

    // Simple single-char superscripts ^0..^9, ^n, ^i
    let sup_pairs = [
        ("^0", "⁰"), ("^1", "¹"), ("^2", "²"), ("^3", "³"), ("^4", "⁴"),
        ("^5", "⁵"), ("^6", "⁶"), ("^7", "⁷"), ("^8", "⁸"), ("^9", "⁹"),
        ("^n", "ⁿ"), ("^i", "ⁱ"),
    ];
    for (pat, rep) in sup_pairs {
        s = s.replace(pat, rep);
    }
    let sub_pairs = [
        ("_0", "₀"), ("_1", "₁"), ("_2", "₂"), ("_3", "₃"), ("_4", "₄"),
        ("_5", "₅"), ("_6", "₆"), ("_7", "₇"), ("_8", "₈"), ("_9", "₉"),
        ("_i", "ᵢ"), ("_n", "ₙ"),
    ];
    for (pat, rep) in sub_pairs {
        s = s.replace(pat, rep);
    }
    s.replace('{', "").replace('}', "")
}

/// Replaces inline `$...$` and display `$$...$$` math blocks inside prose with Unicode math.
pub fn prettify_inline_math(text: &str) -> String {
    let re_display = Regex::new(r"\$\$([^$]+)\$\$").unwrap();
    let step1 = re_display.replace_all(text, |caps: &regex::Captures| {
        render_latex_math_pretty(&caps[1])
    });
    let re_inline = Regex::new(r"\$([^$\n]+)\$").unwrap();
    re_inline
        .replace_all(&step1, |caps: &regex::Captures| {
            render_latex_math_pretty(&caps[1])
        })
        .into_owned()
}
