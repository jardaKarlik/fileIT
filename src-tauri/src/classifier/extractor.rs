// src-tauri/src/classifier/extractor.rs
//
// Text extraction: PDFs use the native text layer (pdf-extract) with Windows
// OCR as a fallback; images use Windows OCR. Office and plaintext formats use
// their own readers.

use crate::types::FileCategory;
use anyhow::{Context, Result};
use log::{info, warn};
use std::io::Read;
use std::path::Path;

const MAX_TEXT_BYTES: usize = 16_384; // 16KB — enough for classification
const MAX_OCR_FILE_BYTES: u64 = 25 * 1024 * 1024;
const MAX_OCR_PAGES: u32 = 3;

/// Extract text from a file. Returns (extracted_text, ocr_was_used).
/// `ocr_enabled` is the Home-screen OCR switch for the scan.
pub async fn extract_text(path: &Path, category: &FileCategory, ocr_enabled: bool) -> Result<(String, bool)> {
    match category {
        FileCategory::Pdf => extract_pdf(path, ocr_enabled).await,
        FileCategory::Image => extract_image_ocr(path, ocr_enabled).await,
        FileCategory::Word if has_ext(path, "doc") => super::formats::extract_legacy_office(path).map(|t| (truncate_text(t), false)),
        FileCategory::Word => extract_docx(path).map(|t| (t, false)),
        FileCategory::PowerPoint => extract_pptx(path).map(|t| (t, false)),
        FileCategory::LibreOffice => extract_odf(path).map(|t| (t, false)),
        FileCategory::Csv | FileCategory::Xml => extract_plain(path).map(|t| (t, false)),
        FileCategory::Text => {
            let is_rtf = path.extension().map(|e| e.eq_ignore_ascii_case("rtf")).unwrap_or(false);
            if is_rtf { extract_rtf(path) } else { extract_plain(path) }.map(|t| (t, false))
        }
        FileCategory::Excel => extract_excel(path).map(|t| (truncate_text(t), false)),
        FileCategory::Email if has_ext(path, "msg") => super::formats::extract_msg(path).map(|t| (truncate_text(t), false)),
        FileCategory::Email => extract_plain(path).map(|t| (t, false)),
        FileCategory::Isdoc => super::formats::extract_isdoc(path).map(|t| (truncate_text(t), false)),
        FileCategory::Xps => super::formats::extract_xps(path).map(|t| (truncate_text(t), false)),
        // .zfo and .zip contain other files; the classifier unpacks them.
        FileCategory::DataBox | FileCategory::Archive => Ok((String::new(), false)),
        FileCategory::Other => Ok((String::new(), false)),
    }
}

const MIN_BODY_WORDS: usize = 20;
const MIN_BODY_PAGE_FRACTION: f64 = 0.5;
/// Furniture detection (repeated headers/footers/page numbers) only makes
/// sense with enough pages to tell "repeats" from "coincidence".
const MIN_PAGES_FOR_FURNITURE: usize = 3;

// pdf_extract::extract_text_from_mem_by_pages can panic on malformed or
// encrypted PDFs, so it runs in spawn_blocking and a panic surfaces as a
// JoinError (the crate's own panic = "unwind" profile keeps this from taking
// the whole process down).
async fn extract_pdf(path: &Path, ocr_enabled: bool) -> Result<(String, bool)> {
    let path_buf = path.to_path_buf();
    let handle = tokio::task::spawn_blocking(move || {
        let bytes = std::fs::read(&path_buf)
            .with_context(|| format!("Reading PDF: {:?}", path_buf))?;
        pdf_extract::extract_text_from_mem_by_pages(&bytes).map_err(|e| anyhow::anyhow!("pdf-extract: {}", e))
    });

    let pages = match tokio::time::timeout(std::time::Duration::from_secs(10), handle).await {
        Ok(Ok(Ok(pages))) => pages,
        Ok(Ok(Err(_))) | Ok(Err(_)) => {
            warn!("pdf-extract failed or panicked for {:?}", path);
            Vec::new()
        }
        Err(_) => {
            warn!("pdf-extract timed out for {:?}", path);
            Vec::new()
        }
    };
    let native = pages.join("\n");

    if has_text_layer(&pages) {
        return Ok((truncate_text(native), false));
    }

    let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(u64::MAX);
    if !ocr_enabled || file_size > MAX_OCR_FILE_BYTES {
        return Ok((truncate_text(native), false));
    }

    let ocr = match run_pdf_ocr_helper(path, MAX_OCR_PAGES).await {
        Ok(text) => text,
        Err(reason) => {
            warn!("PDF OCR helper failed for {:?}: {}", path, reason);
            String::new()
        }
    };

    let ocr_words = ocr.split_whitespace().count();
    if ocr_words >= 3 && ocr_words > native.split_whitespace().count() {
        Ok((truncate_text(ocr), true))
    } else {
        Ok((truncate_text(native), false))
    }
}

/// True when `pages` has a usable native text layer: at least MIN_BODY_WORDS
/// words after repeated furniture (headers, footers, page numbers) is
/// stripped out, spread across at least MIN_BODY_PAGE_FRACTION of the pages.
/// A plain total-word-count threshold passes a one-page letterhead with no
/// body text, or a short deck where every "page" repeats the same title —
/// requiring body words on a fraction of pages catches both.
fn has_text_layer(pages: &[String]) -> bool {
    if pages.is_empty() {
        return false;
    }
    // Too few pages to tell a repeated line from a short, genuine document;
    // fall back to a flat word count over the whole text.
    if pages.len() < MIN_PAGES_FOR_FURNITURE {
        return pages.iter().flat_map(|p| p.split_whitespace()).count() >= MIN_BODY_WORDS;
    }

    let furniture = furniture_lines(pages);
    let mut body_words = 0usize;
    let mut pages_with_body = 0usize;
    for page in pages {
        let mut this_page_words = 0usize;
        for line in page.lines() {
            if furniture.contains(&normalize_line(line)) {
                continue;
            }
            this_page_words += line.split_whitespace().count();
        }
        body_words += this_page_words;
        if this_page_words > 0 {
            pages_with_body += 1;
        }
    }

    body_words >= MIN_BODY_WORDS
        && (pages_with_body as f64 / pages.len() as f64) >= MIN_BODY_PAGE_FRACTION
}

/// Lines that recur, in normalised form, on at least half the pages: running
/// headers/footers, page numbers, letterhead repeated on every page.
fn furniture_lines(pages: &[String]) -> std::collections::HashSet<String> {
    use std::collections::HashMap;
    let mut counts: HashMap<String, usize> = HashMap::new();
    for page in pages {
        let mut seen_this_page = std::collections::HashSet::new();
        for line in page.lines() {
            let norm = normalize_line(line);
            if norm.is_empty() {
                continue;
            }
            if seen_this_page.insert(norm.clone()) {
                *counts.entry(norm).or_insert(0) += 1;
            }
        }
    }
    let threshold = (pages.len() + 1) / 2; // ceil(pages.len() / 2)
    counts.into_iter().filter(|(_, n)| *n >= threshold).map(|(k, _)| k).collect()
}

/// Lowercased, whitespace-collapsed, with digit runs replaced by '#' so that
/// "Page 3 of 12" and "Page 4 of 12" are recognised as the same furniture.
fn normalize_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut last_was_digit = false;
    for ch in line.trim().chars() {
        if ch.is_ascii_digit() {
            if !last_was_digit {
                out.push('#');
            }
            last_was_digit = true;
        } else {
            last_was_digit = false;
            out.extend(ch.to_lowercase());
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

const PDF_OCR_HELPER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Runs the OCR helper as a child process, so a crash or hang in WinRT PDF
/// rendering cannot take the app down. Any failure returns Err and the caller
/// keeps the native text.
async fn run_pdf_ocr_helper(path: &Path, max_pages: u32) -> Result<String, String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::process::Command;

    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let mut child = Command::new(exe)
        .arg("--pdf-ocr-helper")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("spawn: {e}"))?;

    let request = serde_json::json!({ "path": path.to_string_lossy(), "max_pages": max_pages });
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    stdin
        .write_all(format!("{request}\n").as_bytes())
        .await
        .map_err(|e| format!("write: {e}"))?;
    drop(stdin);

    let mut stdout = BufReader::new(child.stdout.take().ok_or("no stdout")?);
    let mut line = String::new();
    let response = match tokio::time::timeout(PDF_OCR_HELPER_TIMEOUT, stdout.read_line(&mut line)).await {
        Err(_) => return Err("timeout".into()),
        Ok(Err(e)) => return Err(format!("read: {e}")),
        Ok(Ok(0)) => return Err("helper exited without output".into()),
        Ok(Ok(_)) => serde_json::from_str::<crate::pdf_ocr_helper::Response>(&line)
            .map_err(|e| format!("protocol: {e}"))?,
    };
    if response.ok {
        Ok(response.text)
    } else {
        Err(response.error.unwrap_or_else(|| "unknown error".into()))
    }
}

async fn extract_image_ocr(path: &Path, ocr_enabled: bool) -> Result<(String, bool)> {
    if !ocr_enabled {
        return Ok((String::new(), false));
    }
    if is_music_cover_image(path) {
        info!("Skipping OCR, album cover in a Music folder: {:?}", path.file_name());
        return Ok((String::new(), false));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let started = std::time::Instant::now();
    let path_buf = path.to_path_buf();
    let outcome = tokio::task::spawn_blocking(move || try_windows_ocr_image(&path_buf)).await;
    let ms = started.elapsed().as_millis();
    match outcome {
        Ok(Ok(text)) => {
            let words = text.split_whitespace().count();
            info!("Windows OCR image {:?}: {} words in {} ms", name, words, ms);
            if words < 3 {
                info!("Windows OCR image {:?}: below 3-word threshold, discarded", name);
                return Ok((String::new(), false));
            }
            Ok((truncate_text(text), true))
        }
        Ok(Err(reason)) => {
            warn!("Windows OCR image {:?} failed after {} ms: {}", name, ms, reason);
            Ok((String::new(), false))
        }
        Err(e) => {
            warn!("Windows OCR image {:?} task failed: {}", name, e);
            Ok((String::new(), false))
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Windows built-in OCR — Windows.Media.Ocr + Windows.Data.Pdf (no dependencies)
// ─────────────────────────────────────────────────────────────────────────────

/// Runs inside the OCR helper process only (see pdf_ocr_helper.rs). Returns
/// Ok(text) or Err(reason) naming the stage that failed, so a silent failure
/// (as the old `Option`-returning version gave) can't hide a setup bug again.
#[cfg(target_os = "windows")]
pub(crate) fn pdf_windows_ocr(path: &Path, max_pages: u32) -> Result<String, String> {
    use windows::{
        core::{Interface, HSTRING},
        Data::Pdf::PdfDocument,
        Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::StorageFile,
        Storage::Streams::{IRandomAccessStream, InMemoryRandomAccessStream},
    };

    let abs = std::fs::canonicalize(path).map_err(|e| format!("canonicalize: {e}"))?;
    let abs = abs.to_str().ok_or("path is not UTF-8")?;
    let abs = abs.strip_prefix(r"\\?\").unwrap_or(abs);
    let h = HSTRING::from(abs);

    let file = StorageFile::GetFileFromPathAsync(&h)
        .and_then(|op| op.get())
        .map_err(|e| format!("StorageFile: {e}"))?;
    let doc = PdfDocument::LoadFromFileAsync(&file)
        .and_then(|op| op.get())
        .map_err(|e| format!("PdfDocument: {e}"))?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|e| format!("OcrEngine: no OCR-capable user profile language ({e})"))?;

    let count = doc.PageCount().map_err(|e| format!("PageCount: {e}"))?;
    let mut text = String::new();

    for i in 0..count.min(max_pages) {
        let page = doc.GetPage(i).map_err(|e| format!("GetPage({i}): {e}"))?;
        let stream = InMemoryRandomAccessStream::new().map_err(|e| format!("stream({i}): {e}"))?;
        page.RenderToStreamAsync(&stream)
            .and_then(|op| op.get())
            .map_err(|e| format!("RenderToStream({i}): {e}"))?;

        let istream: IRandomAccessStream = stream.cast().map_err(|e| format!("cast({i}): {e}"))?;
        istream.Seek(0).map_err(|e| format!("Seek({i}): {e}"))?;

        let decoder = BitmapDecoder::CreateAsync(&istream)
            .and_then(|op| op.get())
            .map_err(|e| format!("BitmapDecoder({i}): {e}"))?;
        let raw = decoder
            .GetSoftwareBitmapAsync()
            .and_then(|op| op.get())
            .map_err(|e| format!("GetSoftwareBitmap({i}): {e}"))?;
        let bitmap = SoftwareBitmap::Convert(&raw, BitmapPixelFormat::Bgra8)
            .map_err(|e| format!("Convert({i}): {e}"))?;

        let result = engine
            .RecognizeAsync(&bitmap)
            .and_then(|op| op.get())
            .map_err(|e| format!("RecognizeAsync({i}): {e}"))?;
        let page_text = result.Text().map_err(|e| format!("Text({i}): {e}"))?;
        text.push_str(&page_text.to_string());
        text.push(' ');
    }

    if text.split_whitespace().count() >= 3 {
        Ok(text)
    } else {
        Err(format!("recognised only {} words across {} page(s)", text.split_whitespace().count(), count.min(max_pages)))
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn pdf_windows_ocr(_path: &Path, _max_pages: u32) -> Result<String, String> {
    Err("Windows OCR is only available on Windows".into())
}

/// Photos under a Music library (album art, usually named folder/cover/
/// front/back/album/artwork) never carry client data — skip OCR for them
/// entirely rather than paying for a probe that will find nothing.
fn is_music_cover_image(path: &Path) -> bool {
    let in_music = path.components().any(|c| c.as_os_str().eq_ignore_ascii_case("Music"));
    if !in_music {
        return false;
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(stem.as_str(), "folder" | "cover" | "front" | "back" | "album" | "artwork")
}

fn is_jpeg(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("jpg") | Some("jpeg")
    )
}

const UPSCALE_MAX_SIDE: u32 = 1000;
const PROBE_MAX_SIDE: u32 = 500;
const PROBE_MIN_WORDS: usize = 3;

#[cfg(target_os = "windows")]
fn try_windows_ocr_image(path: &Path) -> Result<String, String> {
    // JPGs are overwhelmingly photos (people, pets, places) rather than
    // scanned documents, so a cheap low-res probe first avoids the full
    // upscale-and-OCR pass on the common case. PNG/BMP/TIFF skip the probe:
    // they are far more often scans or screenshots.
    if is_jpeg(path) {
        let probe_words = probe_word_count(path);
        if probe_words < PROBE_MIN_WORDS {
            return Err(format!("probe found {probe_words} word(s), skipping full OCR pass"));
        }
    }

    let upscaled = upscaled_copy(path);
    let target = upscaled.as_deref().unwrap_or(path);
    let result = windows_ocr_file(target);
    if let Some(tmp) = upscaled {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

/// Low-cost OCR pass on a downscaled copy, used only to decide whether a JPG
/// is worth the full (upscale-aware) OCR pass. Any failure counts as zero
/// words found — a probe that can't run is treated the same as a photo.
#[cfg(target_os = "windows")]
fn probe_word_count(path: &Path) -> usize {
    let probe = downscaled_probe_copy(path);
    let target = probe.as_deref().unwrap_or(path);
    let words = windows_ocr_file(target).map(|t| t.split_whitespace().count()).unwrap_or(0);
    if let Some(tmp) = probe {
        let _ = std::fs::remove_file(tmp);
    }
    words
}

#[cfg(target_os = "windows")]
fn downscaled_probe_copy(path: &Path) -> Option<std::path::PathBuf> {
    let (w, h) = image::image_dimensions(path).ok()?;
    if w.max(h) <= PROBE_MAX_SIDE {
        return None; // already small enough to probe directly
    }
    let scale = PROBE_MAX_SIDE as f64 / w.max(h) as f64;
    let nw = ((w as f64) * scale).round().max(1.0) as u32;
    let nh = ((h as f64) * scale).round().max(1.0) as u32;
    let img = image::open(path).ok()?;
    let small = img.resize_exact(nw, nh, image::imageops::FilterType::Triangle);
    let out = std::env::temp_dir().join(format!("fileit-probe-{}.bmp", uuid::Uuid::new_v4()));
    small.save_with_format(&out, image::ImageFormat::Bmp).ok()?;
    Some(out)
}

/// 2× bilinear copy of images whose longer side is under UPSCALE_MAX_SIDE.
/// Dimensions are read first, so large photos are never fully decoded.
#[cfg(target_os = "windows")]
fn upscaled_copy(path: &Path) -> Option<std::path::PathBuf> {
    let (w, h) = image::image_dimensions(path).ok()?;
    if w.max(h) >= UPSCALE_MAX_SIDE {
        return None;
    }
    let img = image::open(path).ok()?;
    let big = img.resize_exact(w * 2, h * 2, image::imageops::FilterType::Triangle);
    let out = std::env::temp_dir().join(format!("fileit-ocr-{}.bmp", uuid::Uuid::new_v4()));
    big.save_with_format(&out, image::ImageFormat::Bmp).ok()?;
    Some(out)
}

#[cfg(target_os = "windows")]
fn windows_ocr_file(path: &Path) -> Result<String, String> {
    use windows::{
        core::HSTRING,
        Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::{FileAccessMode, StorageFile},
    };

    let abs = std::fs::canonicalize(path).map_err(|e| format!("canonicalize: {e}"))?;
    let abs = abs.to_str().ok_or("path is not UTF-8")?;
    let abs = abs.strip_prefix(r"\\?\").unwrap_or(abs);
    let h = HSTRING::from(abs);

    let file = StorageFile::GetFileFromPathAsync(&h)
        .and_then(|op| op.get())
        .map_err(|e| format!("StorageFile: {e}"))?;
    let stream = file
        .OpenAsync(FileAccessMode::Read)
        .and_then(|op| op.get())
        .map_err(|e| format!("OpenAsync: {e}"))?;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .and_then(|op| op.get())
        .map_err(|e| format!("BitmapDecoder: {e}"))?;
    let raw = decoder
        .GetSoftwareBitmapAsync()
        .and_then(|op| op.get())
        .map_err(|e| format!("GetSoftwareBitmap: {e}"))?;
    let bitmap = SoftwareBitmap::Convert(&raw, BitmapPixelFormat::Bgra8)
        .map_err(|e| format!("Convert to Bgra8: {e}"))?;

    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|e| format!("OcrEngine: no OCR-capable user profile language ({e})"))?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .and_then(|op| op.get())
        .map_err(|e| format!("RecognizeAsync: {e}"))?;
    let text = result
        .Text()
        .map(|t| t.to_string())
        .map_err(|e| format!("Text: {e}"))?;
    Ok(text)
}

#[cfg(not(target_os = "windows"))]
fn try_windows_ocr_image(_path: &Path) -> Result<String, String> {
    Err("Windows OCR is only available on Windows".into())
}

// ─────────────────────────────────────────────────────────────────────────────
// Office Open XML / plaintext extractors
// ─────────────────────────────────────────────────────────────────────────────

fn extract_docx(path: &Path) -> Result<String> {
    let file = std::fs::File::open(path)
        .with_context(|| format!("Opening DOCX: {:?}", path))?;

    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| "Parsing DOCX as ZIP")?;

    let mut xml_content = String::new();

    if let Ok(mut doc) = zip.by_name("word/document.xml") {
        doc.read_to_string(&mut xml_content)
            .with_context(|| "Reading word/document.xml")?;
    } else {
        return Ok(String::new());
    }

    let text = strip_xml_tags(&xml_content);
    Ok(truncate_text(text))
}

/// Chosen by the first bytes, not the extension: legacy binary (OLE2), OOXML
/// (ZIP) and Excel 2003 XML spreadsheets all occur under both .xls and .xlsx.
fn extract_excel(path: &Path) -> Result<String> {
    let head = read_head(path, 8)?;
    if head.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        let cf = cfb::open(path).with_context(|| format!("Opening OLE spreadsheet: {:?}", path))?;
        if cf.is_stream("/EncryptionInfo") {
            anyhow::bail!("password-protected Excel file, no text available: {:?}", path);
        }
        let text = super::formats::extract_legacy_office(path)?;
        if text.trim().is_empty() {
            anyhow::bail!("OLE file with no readable Excel stream: {:?}", path);
        }
        return Ok(text);
    }
    if head.starts_with(b"PK") {
        return extract_xlsx(path);
    }
    if head.trim_ascii_start().starts_with(b"<") {
        let raw = std::fs::read(path).with_context(|| format!("Reading XML spreadsheet: {:?}", path))?;
        return Ok(strip_xml_tags(&decode_text(&raw)));
    }
    anyhow::bail!("unrecognised spreadsheet format: {:?}", path)
}

fn extract_xlsx(path: &Path) -> Result<String> {
    let file = std::fs::File::open(path)
        .with_context(|| format!("Opening XLSX: {:?}", path))?;

    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| "Parsing XLSX as ZIP")?;

    let mut text = String::new();

    if let Ok(mut shared) = zip.by_name("xl/sharedStrings.xml") {
        let mut xml = String::new();
        shared.read_to_string(&mut xml)?;
        text = strip_xml_tags(&xml);
    }

    Ok(truncate_text(text))
}

/// LibreOffice / OpenDocument (.odt, .ods, .odp): a ZIP whose text is in
/// content.xml, for all three kinds.
fn extract_odf(path: &Path) -> Result<String> {
    let file = std::fs::File::open(path)
        .with_context(|| format!("Opening OpenDocument: {:?}", path))?;
    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| "Parsing OpenDocument as ZIP")?;
    let mut xml = String::new();
    match zip.by_name("content.xml") {
        Ok(mut entry) => {
            entry.read_to_string(&mut xml).with_context(|| "Reading content.xml")?;
        }
        Err(_) => return Ok(String::new()),
    }
    Ok(truncate_text(strip_xml_tags(&xml)))
}

fn extract_pptx(path: &Path) -> Result<String> {
    let file = std::fs::File::open(path)
        .with_context(|| format!("Opening PPTX: {:?}", path))?;
    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| "Parsing PPTX as ZIP")?;
    let mut text = String::new();

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_string();
        if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
            let mut xml = String::new();
            entry.read_to_string(&mut xml)?;
            text.push_str(&strip_xml_tags(&xml));
            text.push(' ');
            if text.len() >= MAX_TEXT_BYTES {
                break;
            }
        }
    }

    Ok(truncate_text(text))
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().map(|e| e.eq_ignore_ascii_case(ext)).unwrap_or(false)
}

pub(crate) fn truncate_for_classification(text: String) -> String {
    truncate_text(text)
}

fn read_head(path: &Path, max: usize) -> Result<Vec<u8>> {
    let file = std::fs::File::open(path)
        .with_context(|| format!("Opening text file: {:?}", path))?;
    let mut buffer = Vec::with_capacity(max);
    // `take` + read_to_end: a single read() may return fewer bytes than asked.
    file.take(max as u64)
        .read_to_end(&mut buffer)
        .with_context(|| "Reading text file")?;
    Ok(buffer)
}

fn extract_plain(path: &Path) -> Result<String> {
    Ok(decode_text(&read_head(path, MAX_TEXT_BYTES)?))
}

/// Decode text bytes: BOM (UTF-8 / UTF-16) → UTF-8 → windows-1250.
/// Czech Windows tools (Notepad before 2019, Excel CSV export, many bank
/// exports) write windows-1250; reading that as UTF-8 destroys every
/// diacritic and with it customer names like "Dvořák".
pub(crate) fn decode_text(bytes: &[u8]) -> String {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        let (text, _) = enc.decode_without_bom_handling(&bytes[bom_len..]);
        return text.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        // Valid UTF-8 cut mid-character by the read limit.
        Err(e) if e.error_len().is_none() => {
            String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned()
        }
        Err(_) => encoding_rs::WINDOWS_1250.decode_without_bom_handling(bytes).0.into_owned(),
    }
}

/// Plain text from an RTF document: drops control words, font/colour/style
/// tables and other destination groups, decodes \'hh (windows-1250) and \uN.
fn extract_rtf(path: &Path) -> Result<String> {
    // RTF is verbose: read more than the text limit so the body is reached.
    let raw = read_head(path, MAX_TEXT_BYTES * 8)?;
    Ok(truncate_text(rtf_to_text(&raw)))
}

fn rtf_to_text(raw: &[u8]) -> String {
    const SKIP_DESTS: &[&str] = &[
        "fonttbl", "colortbl", "stylesheet", "info", "pict", "object",
        "header", "footer", "listtable", "listoverridetable", "rsidtbl",
        "generator", "themedata", "colorschememapping", "latentstyles", "datastore",
    ];
    let mut out = String::new();
    let mut pending: Vec<u8> = Vec::new(); // \'hh bytes awaiting decoding
    // Per group: is it skipped?
    let mut stack: Vec<bool> = vec![false];
    let mut skip_chars = 0usize; // fallback chars after \uN
    let flush = |pending: &mut Vec<u8>, out: &mut String| {
        if !pending.is_empty() {
            out.push_str(&encoding_rs::WINDOWS_1250.decode_without_bom_handling(pending).0);
            pending.clear();
        }
    };
    let mut i = 0;
    while i < raw.len() {
        let skipping = *stack.last().unwrap_or(&false);
        let b = raw[i];
        match b {
            b'{' => {
                flush(&mut pending, &mut out);
                // "{\*" starts an ignorable destination.
                let ignorable = raw.get(i + 1) == Some(&b'\\') && raw.get(i + 2) == Some(&b'*');
                stack.push(skipping || ignorable);
                i += 1;
            }
            b'}' => {
                flush(&mut pending, &mut out);
                if stack.len() > 1 { stack.pop(); }
                i += 1;
            }
            b'\\' => {
                let next = raw.get(i + 1).copied().unwrap_or(b' ');
                if next == b'\'' {
                    let hex = raw.get(i + 2..i + 4).and_then(|h| std::str::from_utf8(h).ok());
                    if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                        if !skipping {
                            if skip_chars > 0 { skip_chars -= 1; } else { pending.push(v); }
                        }
                    }
                    i += 4;
                } else if next.is_ascii_alphabetic() {
                    flush(&mut pending, &mut out);
                    let start = i + 1;
                    let mut j = start;
                    while j < raw.len() && raw[j].is_ascii_alphabetic() { j += 1; }
                    let word = std::str::from_utf8(&raw[start..j]).unwrap_or("");
                    let num_start = j;
                    if j < raw.len() && raw[j] == b'-' { j += 1; }
                    while j < raw.len() && raw[j].is_ascii_digit() { j += 1; }
                    let num: Option<i32> = std::str::from_utf8(&raw[num_start..j]).ok().and_then(|n| n.parse().ok());
                    if j < raw.len() && raw[j] == b' ' { j += 1; }
                    if SKIP_DESTS.contains(&word) {
                        if let Some(top) = stack.last_mut() { *top = true; }
                    } else if !skipping {
                        match word {
                            "par" | "line" | "row" | "sect" | "page" => out.push('\n'),
                            "tab" | "cell" => out.push(' '),
                            "u" => {
                                if let Some(n) = num {
                                    let code = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                                    if let Some(c) = char::from_u32(code) { out.push(c); }
                                    skip_chars = 1; // \uc1 default: one fallback char follows
                                }
                            }
                            _ => {}
                        }
                    }
                    i = j;
                } else {
                    // Escaped symbol: \\ \{ \} or \~ (nbsp), \- etc.
                    if !skipping {
                        match next {
                            b'\\' | b'{' | b'}' => out.push(next as char),
                            b'~' => out.push(' '),
                            _ => {}
                        }
                    }
                    i += 2;
                }
            }
            b'\r' | b'\n' => i += 1,
            _ => {
                if !skipping {
                    if skip_chars > 0 {
                        skip_chars -= 1;
                    } else {
                        flush(&mut pending, &mut out);
                        out.push(b as char);
                    }
                }
                i += 1;
            }
        }
    }
    flush(&mut pending, &mut out);
    out
}

/// Strip XML/HTML tags from a string, preserving text node content.
fn strip_xml_tags(xml: &str) -> String {
    let mut result = String::with_capacity(xml.len() / 3);
    let mut in_tag = false;
    let mut last_was_space = false;

    for ch in xml.chars() {
        match ch {
            '<' => { in_tag = true; }
            '>' => {
                in_tag = false;
                if !last_was_space {
                    result.push(' ');
                    last_was_space = true;
                }
            }
            _ if !in_tag => {
                result.push(ch);
                last_was_space = ch.is_whitespace();
            }
            _ => {}
        }
    }

    result
}

fn truncate_text(text: String) -> String {
    if text.len() <= MAX_TEXT_BYTES {
        text
    } else {
        let end = text.floor_char_boundary(MAX_TEXT_BYTES);
        let truncated = &text[..end];
        match truncated.rfind(char::is_whitespace) {
            Some(pos) => truncated[..pos].to_string(),
            None => truncated.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_cover_images_are_recognised() {
        assert!(is_music_cover_image(Path::new(r"C:\Users\jaros\Music\Band\Album\Folder.jpg")));
        assert!(is_music_cover_image(Path::new(r"C:\Users\jaros\OneDrive\Music\Moje music\Album\cover.png")));
        assert!(is_music_cover_image(Path::new(r"C:\Users\jaros\Music\x\front.jpg")));
        assert!(is_music_cover_image(Path::new(r"C:\Users\jaros\MUSIC\x\ARTWORK.JPG")), "match is case-insensitive");
        // Not a cover-named file, even inside Music — a real photo could live there.
        assert!(!is_music_cover_image(Path::new(r"C:\Users\jaros\Music\Band\IMG_0231.jpg")));
        // Cover-named file, but not inside a Music folder — don't skip it.
        assert!(!is_music_cover_image(Path::new(r"C:\Users\jaros\Downloads\cover.jpg")));
    }

    #[test]
    fn jpeg_extension_detection() {
        assert!(is_jpeg(Path::new("photo.jpg")));
        assert!(is_jpeg(Path::new("photo.JPEG")));
        assert!(!is_jpeg(Path::new("scan.png")));
        assert!(!is_jpeg(Path::new("scan.bmp")));
        assert!(!is_jpeg(Path::new("scan.tif")));
    }

    #[test]
    fn decodes_czech_encodings() {
        // "Dvořák" in windows-1250
        let cp1250 = [0x44, 0x76, 0x6F, 0xF8, 0xE1, 0x6B];
        assert_eq!(decode_text(&cp1250), "Dvořák");
        assert_eq!(decode_text("Dvořák".as_bytes()), "Dvořák");
        // UTF-16LE with BOM
        let mut u16le = vec![0xFF, 0xFE];
        for u in "Řeka".encode_utf16() { u16le.extend_from_slice(&u.to_le_bytes()); }
        assert_eq!(decode_text(&u16le), "Řeka");
        // UTF-8 cut mid-character keeps the valid prefix
        let cut = &"ář".as_bytes()[..3];
        assert_eq!(decode_text(cut), "á");
    }

    #[test]
    fn reads_libreoffice_documents() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("fileit-odf-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("smlouva.odt");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opts: zip::write::SimpleFileOptions = Default::default();
        zip.start_file("mimetype", opts).unwrap();
        zip.write_all(b"application/vnd.oasis.opendocument.text").unwrap();
        zip.start_file("content.xml", opts).unwrap();
        zip.write_all("<office:document-content><office:body><office:text><text:p>Smlouva pro Jan Dvořák</text:p><text:p>IČO 27082440</text:p></office:text></office:body></office:document-content>".as_bytes()).unwrap();
        zip.finish().unwrap();
        let text = extract_odf(&path).unwrap();
        assert!(text.contains("Smlouva pro Jan Dvořák"), "{}", text);
        assert!(text.contains("IČO 27082440"), "{}", text);
        assert_eq!(FileCategory::from_extension("ods"), FileCategory::LibreOffice);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rtf_plain_text() {
        let rtf = br"{\rtf1\ansi\ansicpg1250{\fonttbl{\f0 Arial;}}{\*\generator Word;}\f0 Smlouva pro Jan Dvo\'f8\'e1k\par \u345?ada}";
        let t = rtf_to_text(rtf);
        assert!(t.contains("Smlouva pro Jan Dvořák"), "{}", t);
        assert!(t.contains("řada"), "{}", t);
        assert!(!t.contains("Arial") && !t.contains("Word"), "{}", t);
    }

    #[test]
    fn short_document_falls_back_to_flat_word_count() {
        let pages = vec![vec!["slovo"; 19].join(" ")];
        assert!(!has_text_layer(&pages), "19 words should fail the 20-word minimum");
        let pages = vec![vec!["slovo"; 20].join(" ")];
        assert!(has_text_layer(&pages), "20 words should pass the 20-word minimum");
    }

    #[test]
    fn letterhead_repeated_on_every_page_is_not_body_text() {
        // Five pages, each just the same letterhead line repeated — no real
        // body text anywhere, so this must not pass as a text layer however
        // many pages it spans.
        let pages: Vec<String> = (1..=5).map(|i| format!("Česká spořitelna a.s. Strana {} z 5", i)).collect();
        assert!(!has_text_layer(&pages));
    }

    #[test]
    fn furniture_stripped_but_real_body_text_on_half_the_pages_passes() {
        // 4 pages: a running header/footer on every page, with real body
        // text (20 words, distinct per page as real prose would be) on only
        // 2 of them — right at the 50% boundary, and only reachable after
        // furniture is stripped out. Distinct per-page text also confirms
        // the furniture heuristic doesn't key on word count alone.
        let header = "Smlouva č. 123/2026 — strana";
        let body_line = |word: &str| vec![word; 20].join(" ");
        let pages = vec![
            format!("{} 1\n{}", header, body_line("alfa")),
            format!("{} 2\n", header),
            format!("{} 3\n{}", header, body_line("beta")),
            format!("{} 4\n", header),
        ];
        assert!(has_text_layer(&pages));
    }

    #[test]
    fn furniture_only_across_many_pages_fails() {
        let header = "Smlouva č. 123/2026 — strana";
        let pages: Vec<String> = (1..=6).map(|i| format!("{} {}", header, i)).collect();
        assert!(!has_text_layer(&pages), "no page has any body text at all");
    }
}
