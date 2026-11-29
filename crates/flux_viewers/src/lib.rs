pub mod archive_and_media;
pub mod fluxdoc;
pub mod hex_viewer;
pub mod notebook;
pub mod sqlite_viewer;
pub mod study_suite;
pub mod table_viewer;
pub mod web_preview;

#[cfg(test)]
mod tests {
    use super::sqlite_viewer::*;
    use super::table_viewer::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn sqlite_studio_opens_wal_db_reads_schema_and_runs_readonly_query() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let db_path = std::env::temp_dir().join(format!("nakroth-viewer-{nanos}.sqlite"));
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "PRAGMA journal_mode=WAL; CREATE TABLE heroes (id INT, name TEXT); INSERT INTO heroes VALUES (1, 'Nakroth');",
            )
            .unwrap();
        }
        assert!(is_sqlite_file(&db_path));
        let studio = SqliteStudio::open_read_only(&db_path).unwrap();
        let schema = studio.list_schema().unwrap();
        assert_eq!(schema.len(), 1);
        assert_eq!(schema[0].name, "heroes");
        assert_eq!(schema[0].row_count, Some(1));

        let res = studio.query_read_only("SELECT name FROM heroes", 100).unwrap();
        assert_eq!(res.rows[0][0], "Nakroth");
        assert!(studio.query_read_only("DROP TABLE heroes", 10).is_err());
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn csv_table_viewer_detects_delimiter_sorts_and_computes_stats() {
        let raw = "name;score\nBeta;20\nAlpha;10\nGamma;30\n";
        let mut ds = parse_delimited_table(raw);
        assert_eq!(ds.delimiter, ';');
        ds.sort_by_column(1, true);
        assert_eq!(ds.rows[0][0], "Alpha");
        let stats = ds.numeric_stats(1).unwrap();
        assert_eq!(stats.min, 10.0);
        assert_eq!(stats.max, 30.0);
        assert_eq!(stats.avg, 20.0);
    }

    #[test]
    fn hex_inspector_zip_explorer_and_image_eyedropper_work() {
        use super::archive_and_media::*;
        use super::hex_viewer::*;
        use std::io::Write;

        assert_eq!(detect_binary_format(b"MZ\x90\x00"), BinaryFormatKind::WindowsPe);
        assert_eq!(detect_binary_format(b"\0asm\x01\x00"), BinaryFormatKind::WebAssembly);
        let insp = inspect_bytes_at(&[0x4D, 0x5A, 0x90, 0x00]).unwrap();
        assert_eq!(insp.u8_val, 0x4D);
        assert_eq!(insp.u16_le, Some(0x5A4D));

        // Create in-temp .zip and verify zero-extract tree + preview
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let zpath = std::env::temp_dir().join(format!("nakroth-test-{nanos}.zip"));
        {
            let f = std::fs::File::create(&zpath).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("package.json", opts).unwrap();
            zw.write_all(br#"{"name":"nakroth-theme"}"#).unwrap();
            zw.finish().unwrap();
        }
        let entries = list_zip_entries(&zpath).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "package.json");
        let preview = preview_zip_entry_text(&zpath, "package.json", 1024).unwrap();
        assert!(preview.contains("nakroth-theme"));
        let _ = std::fs::remove_file(&zpath);

        // Eyedropper on nakroth.png
        let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("assets/icon/nakroth.png");
        let sample = sample_image_pixel(&icon, 256, 256).unwrap();
        assert_eq!(sample.width, 512);
        assert!(sample.hex_rgb().starts_with('#'));
    }

    #[test]
    fn fluxdoc_parses_columns_alerts_tables_mermaid_and_multilang() {
        use super::fluxdoc::*;
        let doc_src = r#"# Nakroth FluxDoc
::: Left Column | Right Column
> [!IMPORTANT]
> Zero-Blue Abyssal Crimson policy enforced.

| Crate | Role |
| --- | --- |
| ui | GPUI primitives |

```mermaid
flowchart LR
  A["Editor"] --> B["Agent"]
```

[lang:id]
Halo dari Nakroth
[lang:en]
Hello from Nakroth
"#;
        let doc = parse_fluxdoc(doc_src);
        assert!(doc.blocks.iter().any(|b| matches!(b, FluxBlock::MultiColumn { columns, .. } if columns.len() == 2)));
        assert!(doc.blocks.iter().any(|b| matches!(b, FluxBlock::Alert { kind: AlertKind::Important, .. })));
        assert!(doc.blocks.iter().any(|b| matches!(b, FluxBlock::Table { rows, .. } if rows.len() == 1)));
        assert!(doc.blocks.iter().any(|b| matches!(b, FluxBlock::EmbeddedFlowchart { .. })));
        assert_eq!(doc.available_languages, vec!["id", "en"]);
    }

    #[test]
    fn jupyter_notebook_parses_and_executes_real_python_cell() {
        use super::notebook::*;
        let mut nb = NotebookDocument::from_json_str(
            r#"{"nbformat":4,"nbformat_minor":5,"metadata":{"kernelspec":{"name":"python3"}},"cells":[]}"#,
        )
        .unwrap();
        nb.add_code_cell("print(21 * 2)");
        let res = nb.execute_python_cell(0, "python").unwrap();
        assert!(res.exit_ok);
        assert_eq!(res.stdout.trim(), "42");
        assert_eq!(nb.cells[0].execution_count, Some(1));
    }

    #[test]
    fn lazy_static_server_serves_html_and_design_picker_formats_ai_chip() {
        use super::web_preview::*;
        use std::io::{Read, Write};
        use std::net::TcpStream;

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("nakroth-web-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<h1>Nakroth Preview</h1>").unwrap();

        let srv = LazyStaticServer::start(dir.clone()).unwrap();
        let mut conn = TcpStream::connect(format!("127.0.0.1:{}", srv.port)).unwrap();
        conn.write_all(b"GET /index.html HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        conn.read_to_string(&mut resp).unwrap();
        assert!(resp.contains("200 OK") && resp.contains("Nakroth Preview"));
        drop(srv);
        let _ = std::fs::remove_dir_all(&dir);

        let picked = PickedDomElement {
            tag_name: "BUTTON".into(),
            id: Some("cta".into()),
            class_list: vec!["btn-primary".into()],
            css_selector: "#cta".into(),
            outer_html_snippet: "<button id=\"cta\" class=\"btn-primary\">Go</button>".into(),
            width: 120.0,
            height: 36.0,
        };
        assert_eq!(picked.context_chip_label(), "⌖ <button.btn-primary>");
        assert!(DESIGN_PICKER_JS.contains("#ff1f4b"));
    }

    #[test]
    fn study_suite_exports_and_reads_docx_pdf_xlsx_pptx_math_citations_and_html() {
        use super::study_suite::*;
        use std::io::Write;

        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let md = "# Makalah Uji\n\nRumus energi: $$E = mc^2$$ dan $\\alpha + \\beta \\leq \\infty$.\n\n- Poin pertama\n- Poin kedua\n\n| Kolom | Nilai |\n| --- | --- |\n| Skor | 98 |\n";

        // 1. Export & roundtrip DOCX
        let docx_path = std::env::temp_dir().join(format!("nakroth-study-{nanos}.docx"));
        export_markdown_to_docx(md, "Makalah Uji", &docx_path).unwrap();
        let docx = extract_docx_structured(&docx_path).unwrap();
        assert!(docx.plain_text.contains("Makalah Uji"));
        assert!(docx.plain_text.contains("E = mc²"));
        assert!(docx.blocks.iter().any(|b| matches!(b, DocxBlock::Table(r) if r.len() == 2)));
        let _ = std::fs::remove_file(&docx_path);

        // 2. Export & roundtrip PDF
        let pdf_path = std::env::temp_dir().join(format!("nakroth-study-{nanos}.pdf"));
        export_markdown_to_pdf(md, "Makalah Uji", &pdf_path).unwrap();
        let pdf = extract_pdf_document(&pdf_path).unwrap();
        assert_eq!(pdf.page_count, 1);
        assert!(pdf.pages[0].text.contains("Makalah Uji"));
        let hits = search_pdf_document(&pdf, "Poin pertama");
        assert_eq!(hits.len(), 1);
        let _ = std::fs::remove_file(&pdf_path);

        // 3. Synthetic XLSX & PPTX readers
        let xlsx_path = std::env::temp_dir().join(format!("nakroth-study-{nanos}.xlsx"));
        {
            let f = std::fs::File::create(&xlsx_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("xl/workbook.xml", opts).unwrap();
            zw.write_all(br#"<workbook><sheets><sheet name="Nilai" sheetId="1"/></sheets></workbook>"#).unwrap();
            zw.start_file("xl/sharedStrings.xml", opts).unwrap();
            zw.write_all(br#"<sst><si><t>Nama</t></si><si><t>Nakroth</t></si></sst>"#).unwrap();
            zw.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
            zw.write_all(br#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>100</v></c></row><row r="2"><c r="A2" t="s"><v>1</v></c><c r="B2"><v>99</v></c></row></sheetData></worksheet>"#).unwrap();
            zw.finish().unwrap();
        }
        let wb = extract_xlsx_workbook(&xlsx_path).unwrap();
        assert_eq!(wb.sheets[0].name, "Nilai");
        assert_eq!(wb.sheets[0].rows[1][0], "Nakroth");
        let _ = std::fs::remove_file(&xlsx_path);

        let pptx_path = std::env::temp_dir().join(format!("nakroth-study-{nanos}.pptx"));
        {
            let f = std::fs::File::create(&pptx_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("ppt/slides/slide1.xml", opts).unwrap();
            zw.write_all(br#"<p:sld><a:p><a:r><a:t>Judul Slide</a:t></a:r></a:p><a:p><a:r><a:t>Isi materi kuliah</a:t></a:r></a:p></p:sld>"#).unwrap();
            zw.start_file("ppt/notesSlides/notesSlide1.xml", opts).unwrap();
            zw.write_all(br#"<p:notes><a:p><a:r><a:t>Catatan dosen</a:t></a:r></a:p></p:notes>"#).unwrap();
            zw.finish().unwrap();
        }
        let deck = extract_pptx_deck(&pptx_path).unwrap();
        assert_eq!(deck.slides[0].title, "Judul Slide");
        assert_eq!(deck.slides[0].speaker_notes, "Catatan dosen");
        let _ = std::fs::remove_file(&pptx_path);

        // 4. Stats, Citations, Templates, Math & HTML clipper
        let stats = compute_document_stats(md);
        assert!(stats.words >= 15);
        assert_eq!(stats.estimated_pages, 1);
        let cit = parse_quick_citation_input("Vaswani et al. | 2017 | Attention Is All You Need | NeurIPS | 10.48550/arXiv.1706.03762");
        assert!(format_citation(&cit, CitationStyle::Apa7).contains("(2017)"));
        assert!(format_citation(&cit, CitationStyle::Ieee).contains("[1]"));
        assert_eq!(builtin_study_templates().len(), 5);
        assert_eq!(render_latex_math_pretty(r"\frac{a}{b} + \sqrt{x}"), "(a)/(b) + √(x)");
        let clipped = html_to_clean_markdown("<html><head><title>Paper</title><script>bad()</script></head><body><h1>Intro</h1><p>Hello world</p></body></html>", "https://example.org");
        assert!(clipped.contains("# Paper") && clipped.contains("Hello world") && !clipped.contains("bad()"));
    }
}
