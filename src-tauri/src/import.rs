//! Turning documents into scripts: Word (.docx), OpenDocument (.odt), PDF,
//! and plain text / Markdown. Headings become `# sections`, bold stays
//! `**bold**`, and everything else becomes plain paragraphs.

use anyhow::{anyhow, bail, Context, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use serde::Serialize;
use std::io::Read;
use std::path::Path;

const MAX_FILE: u64 = 50 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub title: String,
    pub body: String,
}

pub const EXTENSIONS: &[&str] = &["txt", "md", "markdown", "text", "docx", "odt", "pdf"];

pub fn import_file(path: &Path) -> Result<Imported> {
    let meta = std::fs::metadata(path).with_context(|| format!("can't open {}", path.display()))?;
    if meta.len() > MAX_FILE {
        bail!("that file is too large (over 50 MB)");
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let bytes = std::fs::read(path)?;
    let body = match ext.as_str() {
        "docx" => docx(&bytes)?,
        "odt" => odt(&bytes)?,
        "pdf" => pdf(&bytes)?,
        _ => String::from_utf8_lossy(&bytes).replace("\r\n", "\n"),
    };
    let body = tidy(&body);
    if body.trim().is_empty() {
        bail!(if ext == "pdf" {
            "no text found. It may be a scanned PDF, which has only images of text"
        } else {
            "no text found in that file"
        });
    }
    let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported script").to_string();
    Ok(Imported { title, body })
}

// ---- Word ------------------------------------------------------------------

fn zip_entry(bytes: &[u8], name: &str) -> Result<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| anyhow!("that file is damaged or isn't a real document"))?;
    let entry = zip.by_name(name).map_err(|_| anyhow!("that file is damaged or isn't a real document"))?;
    let mut xml = String::new();
    entry.take(64 * 1024 * 1024).read_to_string(&mut xml)?;
    Ok(xml)
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.try_get_attribute(name).ok().flatten().map(|a| a.value.to_string())
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => return None,
    })
}

/// A run of text with one formatting, inside a paragraph.
#[derive(Default)]
struct Para {
    heading: Option<usize>,
    runs: Vec<(String, bool)>,
}

impl Para {
    fn push(&mut self, text: &str, bold: bool) {
        match self.runs.last_mut() {
            Some((t, b)) if *b == bold => t.push_str(text),
            _ => self.runs.push((text.to_string(), bold)),
        }
    }

    fn render(&self) -> String {
        let mut out = String::new();
        let plain = self.heading.is_some() || self.runs.iter().all(|(_, b)| *b);
        for (text, bold) in &self.runs {
            if *bold && !plain && !text.trim().is_empty() {
                // Keep spaces outside the markers so `**word**` parses.
                let lead = &text[..text.len() - text.trim_start().len()];
                let trail = &text[text.trim_end().len()..];
                out.push_str(&format!("{lead}**{}**{trail}", text.trim()));
            } else {
                out.push_str(text);
            }
        }
        let out = out.trim().to_string();
        match self.heading {
            Some(_) if !out.is_empty() => format!("# {out}"),
            _ => out,
        }
    }
}

fn heading_level(style: &str) -> Option<usize> {
    let s = style.to_lowercase().replace([' ', '_', '-'], "");
    if s == "title" || s == "subtitle" {
        return Some(1);
    }
    s.strip_prefix("heading").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=6).contains(n))
}

fn docx(bytes: &[u8]) -> Result<String> {
    let xml = zip_entry(bytes, "word/document.xml")?;
    let mut reader = Reader::from_str(&xml);
    let mut paras: Vec<String> = Vec::new();
    let mut para = Para::default();
    let (mut in_para, mut in_run_props, mut in_text, mut bold, mut deleted) = (false, false, false, false, false);
    loop {
        match reader.read_event().map_err(|e| anyhow!("couldn't read the document: {e}"))? {
            Event::Start(e) | Event::Empty(e) => {
                match e.local_name().as_ref() {
                    "p" => {
                        in_para = true;
                        para = Para::default();
                    }
                    "pStyle" => para.heading = attr(&e, "w:val").as_deref().and_then(heading_level),
                    "outlineLvl" => {
                        if para.heading.is_none() {
                            para.heading = attr(&e, "w:val").and_then(|v| v.parse::<usize>().ok()).map(|n| n + 1);
                        }
                    }
                    "r" => bold = false,
                    "rPr" => in_run_props = true,
                    "b" if in_run_props => {
                        bold = !matches!(attr(&e, "w:val").as_deref(), Some("0" | "false" | "off"));
                    }
                    "t" => in_text = true,
                    "del" => deleted = true,
                    "tab" if in_para => para.push(" ", bold),
                    "br" | "cr" if in_para => para.push("\n", bold),
                    _ => {}
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                "p" => {
                    in_para = false;
                    let text = para.render();
                    if !text.is_empty() {
                        paras.push(text);
                    }
                }
                "rPr" => in_run_props = false,
                "t" => in_text = false,
                "del" => deleted = false,
                _ => {}
            },
            Event::Text(t) if in_text && !deleted => para.push(&t, bold),
            Event::GeneralRef(r) if in_text && !deleted => {
                let c = entity(&r).or_else(|| r.resolve_char_ref().ok().flatten());
                if let Some(c) = c {
                    para.push(&c.to_string(), bold);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(paras.join("\n\n"))
}

// ---- OpenDocument -------------------------------------------------------------

fn odt(bytes: &[u8]) -> Result<String> {
    let xml = zip_entry(bytes, "content.xml")?;
    let mut reader = Reader::from_str(&xml);
    let mut paras: Vec<String> = Vec::new();
    let mut para = Para::default();
    let mut depth = 0usize; // nesting of text:p / text:h
    loop {
        match reader.read_event().map_err(|e| anyhow!("couldn't read the document: {e}"))? {
            Event::Start(e) => match e.local_name().as_ref() {
                "p" | "h" => {
                    if depth == 0 {
                        para = Para::default();
                        if e.local_name().as_ref() == "h" {
                            para.heading = Some(1);
                        }
                    }
                    depth += 1;
                }
                "note" => depth += 100, // skip footnotes
                _ => {}
            },
            Event::Empty(e) if depth > 0 && depth < 100 => match e.local_name().as_ref() {
                "s" | "tab" => para.push(" ", false),
                "line-break" => para.push("\n", false),
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                "p" | "h" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let text = para.render();
                        if !text.is_empty() {
                            paras.push(text);
                        }
                    }
                }
                "note" => depth = depth.saturating_sub(100),
                _ => {}
            },
            Event::Text(t) if depth > 0 && depth < 100 => para.push(&t, false),
            Event::GeneralRef(r) if depth > 0 && depth < 100 => {
                if let Some(c) = entity(&r).or_else(|| r.resolve_char_ref().ok().flatten()) {
                    para.push(&c.to_string(), false);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(paras.join("\n\n"))
}

// ---- PDF --------------------------------------------------------------------

fn pdf(bytes: &[u8]) -> Result<String> {
    // pdf-extract can panic on unusual files; keep that from taking the app down.
    let owned = bytes.to_vec();
    let text = std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem(&owned))
        .map_err(|_| anyhow!("couldn't read that PDF"))?
        .map_err(|e| anyhow!("couldn't read that PDF: {e}"))?;
    Ok(reflow_pdf(&text))
}

/// PDF text comes out one visual line at a time. Join lines back into
/// paragraphs, mend words broken with a hyphen, and drop page numbers.
pub fn reflow_pdf(text: &str) -> String {
    let mut paras: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, paras: &mut Vec<String>| {
        let t = cur.trim().to_string();
        if !t.is_empty() {
            paras.push(t);
        }
        cur.clear();
    };
    for raw in text.replace('\u{c}', "\n\n").lines() {
        let line = raw.trim();
        if line.is_empty() {
            flush(&mut cur, &mut paras);
            continue;
        }
        // Page numbers like "12", "- 12 -", "Page 3 of 9".
        let lower = line.to_lowercase();
        let digits_only = line.trim_matches(|c: char| c == '-' || c == '–' || c.is_whitespace()).chars().all(|c| c.is_ascii_digit());
        if digits_only || (lower.starts_with("page ") && lower.split_whitespace().all(|w| w == "page" || w == "of" || w.chars().all(|c| c.is_ascii_digit()))) {
            continue;
        }
        if cur.is_empty() {
            cur.push_str(line);
        } else if cur.ends_with('-') && line.chars().next().is_some_and(|c| c.is_lowercase()) {
            cur.pop();
            cur.push_str(line);
        } else {
            cur.push(' ');
            cur.push_str(line);
        }
    }
    flush(&mut cur, &mut paras);
    paras.join("\n\n")
}

/// Normalise spacing: no runs of blank lines, no trailing spaces, no stray
/// non-breaking or zero-width spaces.
pub fn tidy(text: &str) -> String {
    let text = text.replace(['\u{a0}', '\u{2007}', '\u{202f}'], " ").replace(['\u{200b}', '\u{feff}'], "");
    let mut out = String::new();
    let mut blank = 0;
    for line in text.lines() {
        let l = line.trim_end();
        if l.trim().is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(l);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(name: &str, content: &str) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(content.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn docx_headings_bold_and_entities() {
        let xml = r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body>
          <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Intro</w:t></w:r></w:p>
          <w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>big</w:t></w:r><w:r><w:t xml:space="preserve"> world &amp; you</w:t></w:r></w:p>
          <w:p></w:p>
          <w:p><w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t>Not bold</w:t></w:r><w:del><w:r><w:t>gone</w:t></w:r></w:del></w:p>
        </w:body></w:document>"#;
        let out = docx(&make_zip("word/document.xml", xml)).unwrap();
        assert_eq!(out, "# Intro\n\nHello **big** world & you\n\nNot bold");
    }

    #[test]
    fn odt_paragraphs() {
        let xml = r#"<office:document-content xmlns:office="o" xmlns:text="t"><office:body><office:text>
          <text:h text:outline-level="1">Title</text:h>
          <text:p>One<text:s/>two<text:note><text:p>footnote</text:p></text:note></text:p>
        </office:text></office:body></office:document-content>"#;
        let out = odt(&make_zip("content.xml", xml)).unwrap();
        assert_eq!(out, "# Title\n\nOne two");
    }

    #[test]
    fn pdf_reflow() {
        let text = "Good evening every-\none and wel-\ncome.\nSecond line here.\n\n12\n\nNext para.\nPage 2 of 9\n";
        assert_eq!(reflow_pdf(text), "Good evening everyone and welcome. Second line here.\n\nNext para.");
    }
}
