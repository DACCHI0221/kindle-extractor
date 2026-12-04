use crate::models::{LogLevel, WorkerEvent};
use flate2::read::{DeflateDecoder, ZlibDecoder};
use image::{ColorType, ImageEncoder};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use regex::Regex;
use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{BufWriter, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::sync::mpsc::UnboundedSender;
use zip::ZipArchive;

static RE_DOCX_IMAGE_NUM: OnceLock<Regex> = OnceLock::new();

fn re_docx_image_num() -> &'static Regex {
    RE_DOCX_IMAGE_NUM.get_or_init(|| Regex::new(r"image(\d+)").unwrap())
}

pub fn sort_docx_media_paths(paths: &mut [String]) {
    paths.sort_by_key(|p| {
        re_docx_image_num()
            .captures(p)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<u64>().ok())
            .unwrap_or(0)
    });
}

fn extract_from_docx(
    file_path: &Path,
    output_root: &Path,
    cancel: &AtomicBool,
) -> Result<usize, String> {
    let file = File::open(file_path).map_err(|e| format!("DOCX 열기 실패: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|_| "손상된 DOCX 파일입니다.".to_string())?;

    let mut media_files: Vec<String> = (0..archive.len())
        .filter_map(|i| {
            archive.by_index(i).ok().and_then(|f| {
                let name = f.name().to_string();
                if name.starts_with("word/media/") && !name.ends_with('/') {
                    Some(name)
                } else {
                    None
                }
            })
        })
        .collect();

    sort_docx_media_paths(&mut media_files);

    let stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("docx_images");
    let save_dir = output_root.join(stem);
    fs::create_dir_all(&save_dir).map_err(|e| format!("출력 폴더 생성 실패: {e}"))?;

    let mut count = 0usize;
    for media_name in media_files {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut entry = archive
            .by_name(&media_name)
            .map_err(|e| format!("미디어 읽기 실패 ({media_name}): {e}"))?;
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| format!("미디어 바이트 읽기 실패 ({media_name}): {e}"))?;
        let ext = Path::new(&media_name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("bin");
        count += 1;
        let out_path = save_dir.join(format!("image_{count}.{ext}"));
        fs::write(&out_path, &bytes).map_err(|e| format!("이미지 저장 실패: {e}"))?;
    }

    Ok(count)
}

#[derive(Debug, Clone)]
enum PdfColorSpace {
    Gray,
    Rgb,
    Cmyk,
    Indexed { base_channels: usize, palette: Vec<u8> },
}

fn resolve_dict<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d),
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    }
}

fn resolve_object<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a Object> {
    match obj {
        Object::Reference(id) => doc.get_object(*id).ok(),
        other => Some(other),
    }
}

fn get_filters(doc: &Document, dict: &Dictionary) -> Vec<String> {
    let Ok(filter_obj) = dict.get(b"Filter") else {
        return Vec::new();
    };
    let resolved = resolve_object(doc, filter_obj).unwrap_or(filter_obj);
    match resolved {
        Object::Name(n) => vec![String::from_utf8_lossy(n).to_string()],
        Object::Array(arr) => arr
            .iter()
            .filter_map(|item| {
                let r = resolve_object(doc, item).unwrap_or(item);
                if let Object::Name(n) = r {
                    Some(String::from_utf8_lossy(n).to_string())
                } else {
                    None
                }
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn dict_u32(doc: &Document, dict: &Dictionary, key: &[u8]) -> Option<u32> {
    let obj = dict.get(key).ok()?;
    let r = resolve_object(doc, obj).unwrap_or(obj);
    match r {
        Object::Integer(v) if *v >= 0 => Some(*v as u32),
        _ => None,
    }
}

fn resolve_color_space(doc: &Document, dict: &Dictionary) -> Option<PdfColorSpace> {
    let cs_obj = dict.get(b"ColorSpace").ok()?;
    resolve_color_space_obj(doc, cs_obj)
}

fn resolve_color_space_obj(doc: &Document, cs_obj: &Object) -> Option<PdfColorSpace> {
    let r = resolve_object(doc, cs_obj).unwrap_or(cs_obj);
    match r {
        Object::Name(n) => match n.as_slice() {
            b"DeviceGray" | b"CalGray" => Some(PdfColorSpace::Gray),
            b"DeviceRGB" | b"CalRGB" => Some(PdfColorSpace::Rgb),
            b"DeviceCMYK" => Some(PdfColorSpace::Cmyk),
            _ => None,
        },
        Object::Array(arr) if !arr.is_empty() => {
            let head = resolve_object(doc, &arr[0]).unwrap_or(&arr[0]);
            if let Object::Name(n) = head {
                match n.as_slice() {
                    b"DeviceGray" | b"CalGray" => Some(PdfColorSpace::Gray),
                    b"DeviceRGB" | b"CalRGB" => Some(PdfColorSpace::Rgb),
                    b"DeviceCMYK" => Some(PdfColorSpace::Cmyk),
                    b"ICCBased" if arr.len() >= 2 => {
                        if let Some(Object::Stream(s)) = resolve_object(doc, &arr[1]) {
                            let n_ch = dict_u32(doc, &s.dict, b"N").unwrap_or(3);
                            return match n_ch {
                                1 => Some(PdfColorSpace::Gray),
                                4 => Some(PdfColorSpace::Cmyk),
                                _ => Some(PdfColorSpace::Rgb),
                            };
                        }
                        Some(PdfColorSpace::Rgb)
                    }
                    b"Indexed" if arr.len() >= 4 => {
                        let base = resolve_color_space_obj(doc, &arr[1])
                            .unwrap_or(PdfColorSpace::Rgb);
                        let base_channels = match base {
                            PdfColorSpace::Gray => 1,
                            PdfColorSpace::Cmyk => 4,
                            _ => 3,
                        };
                        let lookup = resolve_object(doc, &arr[3]).unwrap_or(&arr[3]);
                        let palette = match lookup {
                            Object::String(bytes, _) => bytes.clone(),
                            Object::Stream(s) => s.decompressed_content().unwrap_or_else(|_| s.content.clone()),
                            _ => Vec::new(),
                        };
                        if palette.is_empty() {
                            None
                        } else {
                            Some(PdfColorSpace::Indexed {
                                base_channels,
                                palette,
                            })
                        }
                    }
                    _ => None,
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn cmyk_to_rgb(c: u8, m: u8, y: u8, k: u8) -> [u8; 3] {
    let cf = c as f32 / 255.0;
    let mf = m as f32 / 255.0;
    let yf = y as f32 / 255.0;
    let kf = k as f32 / 255.0;
    let r = (255.0 * (1.0 - cf) * (1.0 - kf)).round().clamp(0.0, 255.0) as u8;
    let g = (255.0 * (1.0 - mf) * (1.0 - kf)).round().clamp(0.0, 255.0) as u8;
    let b = (255.0 * (1.0 - yf) * (1.0 - kf)).round().clamp(0.0, 255.0) as u8;
    [r, g, b]
}

fn decompress_pdf_stream(stream: &Stream) -> Option<Vec<u8>> {
    if let Ok(decompressed) = stream.decompressed_content() {
        return Some(decompressed);
    }
    // Fallback raw content when no filter is set
    if !stream.dict.has(b"Filter") {
        return Some(stream.content.clone());
    }
    None
}

fn encode_png_file(path: &Path, width: u32, height: u32, color: ColorType, data: &[u8]) -> Result<(), String> {
    let file = File::create(path).map_err(|e| format!("PNG 파일 생성 실패: {e}"))?;
    let writer = BufWriter::new(file);
    let encoder = image::codecs::png::PngEncoder::new(writer);
    encoder
        .write_image(data, width, height, color.into())
        .map_err(|e| format!("PNG 인코딩 실패: {e}"))
}

fn decode_flate_bytes(data: &[u8]) -> Option<Vec<u8>> {
    let mut z = ZlibDecoder::new(data);
    let mut out = Vec::new();
    if z.read_to_end(&mut out).is_ok() && !out.is_empty() {
        return Some(out);
    }
    let mut d = DeflateDecoder::new(data);
    let mut out2 = Vec::new();
    if d.read_to_end(&mut out2).is_ok() && !out2.is_empty() {
        return Some(out2);
    }
    None
}

fn try_decode_chained_image_stream(stream: &Stream, filters: &[String]) -> Option<Vec<u8>> {
    if filters.len() <= 1 {
        return Some(stream.content.clone());
    }
    let prefix = &filters[..filters.len() - 1];
    if prefix.iter().all(|f| f == "FlateDecode") {
        let mut buf = stream.content.clone();
        for _ in prefix {
            buf = decode_flate_bytes(&buf)?;
        }
        return Some(buf);
    }
    None
}

fn unpack_1bit_gray_rows(raw: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let w = width as usize;
    let h = height as usize;
    let stride = w.div_ceil(8);
    if raw.len() < stride.saturating_mul(h) {
        return None;
    }
    let mut pixels = Vec::with_capacity(w.saturating_mul(h));
    for y in 0..h {
        let row = &raw[y * stride..(y + 1) * stride];
        for x in 0..w {
            let bit = (row[x / 8] >> (7 - (x % 8))) & 1;
            pixels.push(if bit == 0 { 0 } else { 255 });
        }
    }
    Some(pixels)
}

fn try_extract_pdf_image_stream(
    doc: &Document,
    stream: &Stream,
    save_dir: &Path,
    next_index: usize,
) -> Result<Option<PathBuf>, String> {
    let filters = get_filters(doc, &stream.dict);
    let last_filter = filters.last().map(String::as_str).unwrap_or("");

    // Direct or Flate-wrapped JPEG / JP2 streams
    if last_filter == "DCTDecode" {
        let bytes = try_decode_chained_image_stream(stream, &filters).ok_or_else(|| {
            format!("지원되지 않는 복합 DCTDecode 필터: {:?}", filters)
        })?;
        let out_path = save_dir.join(format!("image_{next_index}.jpg"));
        fs::write(&out_path, &bytes).map_err(|e| format!("JPG 저장 실패: {e}"))?;
        return Ok(Some(out_path));
    }
    if last_filter == "JPXDecode" {
        let bytes = try_decode_chained_image_stream(stream, &filters).ok_or_else(|| {
            format!("지원되지 않는 복합 JPXDecode 필터: {:?}", filters)
        })?;
        let out_path = save_dir.join(format!("image_{next_index}.jp2"));
        fs::write(&out_path, &bytes).map_err(|e| format!("JP2 저장 실패: {e}"))?;
        return Ok(Some(out_path));
    }

    // Raw / Flate-compressed pixel buffers
    let width = dict_u32(doc, &stream.dict, b"Width").ok_or("Width 누락")?;
    let height = dict_u32(doc, &stream.dict, b"Height").ok_or("Height 누락")?;
    let bpc = dict_u32(doc, &stream.dict, b"BitsPerComponent").unwrap_or(8);
    if width == 0 || height == 0 || (bpc != 8 && bpc != 1) {
        return Err(format!("지원되지 않는 픽셀 포맷 ({width}x{height}, {bpc}bpc)"));
    }

    let raw = decompress_pdf_stream(stream).ok_or_else(|| {
        format!("지원되지 않는 압축 필터: {:?}", filters)
    })?;

    if bpc == 1 {
        let pixels = unpack_1bit_gray_rows(&raw, width, height)
            .ok_or_else(|| "1-bit 이미지 버퍼 크기 부족".to_string())?;
        let out_path = save_dir.join(format!("image_{next_index}.png"));
        encode_png_file(&out_path, width, height, ColorType::L8, &pixels)?;
        return Ok(Some(out_path));
    }

    let cs = resolve_color_space(doc, &stream.dict).unwrap_or(PdfColorSpace::Rgb);
    let px_count = (width as usize).saturating_mul(height as usize);

    // Optional SMask alpha channel
    let smask_alpha: Option<Vec<u8>> = stream
        .dict
        .get(b"SMask")
        .ok()
        .and_then(|obj| resolve_object(doc, obj))
        .and_then(|obj| match obj {
            Object::Stream(sm) => decompress_pdf_stream(sm),
            _ => None,
        })
        .filter(|buf| buf.len() >= px_count);

    let out_path = save_dir.join(format!("image_{next_index}.png"));

    match cs {
        PdfColorSpace::Gray => {
            if raw.len() < px_count {
                return Err("Grayscale 버퍼 크기 부족".to_string());
            }
            if let Some(alpha) = smask_alpha {
                let mut rgba = Vec::with_capacity(px_count * 4);
                for i in 0..px_count {
                    let g = raw[i];
                    rgba.extend_from_slice(&[g, g, g, alpha[i]]);
                }
                encode_png_file(&out_path, width, height, ColorType::Rgba8, &rgba)?;
            } else {
                encode_png_file(&out_path, width, height, ColorType::L8, &raw[..px_count])?;
            }
        }
        PdfColorSpace::Rgb => {
            if raw.len() < px_count * 3 {
                return Err("RGB 버퍼 크기 부족".to_string());
            }
            if let Some(alpha) = smask_alpha {
                let mut rgba = Vec::with_capacity(px_count * 4);
                for i in 0..px_count {
                    let b = i * 3;
                    rgba.extend_from_slice(&[raw[b], raw[b + 1], raw[b + 2], alpha[i]]);
                }
                encode_png_file(&out_path, width, height, ColorType::Rgba8, &rgba)?;
            } else {
                encode_png_file(
                    &out_path,
                    width,
                    height,
                    ColorType::Rgb8,
                    &raw[..px_count * 3],
                )?;
            }
        }
        PdfColorSpace::Cmyk => {
            if raw.len() < px_count * 4 {
                return Err("CMYK 버퍼 크기 부족".to_string());
            }
            if let Some(alpha) = smask_alpha {
                let mut rgba = Vec::with_capacity(px_count * 4);
                for i in 0..px_count {
                    let b = i * 4;
                    let [r, g, bl] = cmyk_to_rgb(raw[b], raw[b + 1], raw[b + 2], raw[b + 3]);
                    rgba.extend_from_slice(&[r, g, bl, alpha[i]]);
                }
                encode_png_file(&out_path, width, height, ColorType::Rgba8, &rgba)?;
            } else {
                let mut rgb = Vec::with_capacity(px_count * 3);
                for i in 0..px_count {
                    let b = i * 4;
                    rgb.extend_from_slice(&cmyk_to_rgb(raw[b], raw[b + 1], raw[b + 2], raw[b + 3]));
                }
                encode_png_file(&out_path, width, height, ColorType::Rgb8, &rgb)?;
            }
        }
        PdfColorSpace::Indexed {
            base_channels,
            palette,
        } => {
            if raw.len() < px_count {
                return Err("Indexed 버퍼 크기 부족".to_string());
            }
            let mut rgba_or_rgb = Vec::with_capacity(px_count * 4);
            for i in 0..px_count {
                let idx = raw[i] as usize;
                let off = idx * base_channels;
                let [r, g, b] = if off + base_channels <= palette.len() {
                    match base_channels {
                        1 => {
                            let v = palette[off];
                            [v, v, v]
                        }
                        4 => cmyk_to_rgb(
                            palette[off],
                            palette[off + 1],
                            palette[off + 2],
                            palette[off + 3],
                        ),
                        _ => [palette[off], palette[off + 1], palette[off + 2]],
                    }
                } else {
                    [0, 0, 0]
                };
                if let Some(alpha) = &smask_alpha {
                    rgba_or_rgb.extend_from_slice(&[r, g, b, alpha[i]]);
                } else {
                    rgba_or_rgb.extend_from_slice(&[r, g, b]);
                }
            }
            let ct = if smask_alpha.is_some() {
                ColorType::Rgba8
            } else {
                ColorType::Rgb8
            };
            encode_png_file(&out_path, width, height, ct, &rgba_or_rgb)?;
        }
    }

    Ok(Some(out_path))
}

fn collect_xobjects_from_resources(
    doc: &Document,
    resources: &Dictionary,
    save_dir: &Path,
    seen_ids: &mut HashSet<ObjectId>,
    img_count: &mut usize,
    tx: &UnboundedSender<WorkerEvent>,
    cancel: &AtomicBool,
) {
    let Ok(xobj_entry) = resources.get(b"XObject") else {
        return;
    };
    let Some(xobj_dict) = resolve_dict(doc, xobj_entry) else {
        return;
    };

    for (_name, val) in xobj_dict.iter() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(obj_id) = val.as_reference() else {
            continue;
        };
        if !seen_ids.insert(obj_id) {
            continue;
        }
        let Ok(Object::Stream(stream)) = doc.get_object(obj_id) else {
            continue;
        };
        let subtype = stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
            .unwrap_or(b"");

        if subtype == b"Image" {
            match try_extract_pdf_image_stream(doc, stream, save_dir, *img_count + 1) {
                Ok(Some(_path)) => {
                    *img_count += 1;
                }
                Ok(None) => {}
                Err(reason) => {
                    let _ = tx.send(WorkerEvent::Log(
                        LogLevel::Debug,
                        format!("  └ 일부 이미지 스킵 ({:?}): {reason}", obj_id),
                    ));
                }
            }
        } else if subtype == b"Form" {
            if let Ok(sub_res_obj) = stream.dict.get(b"Resources") {
                if let Some(sub_res) = resolve_dict(doc, sub_res_obj) {
                    collect_xobjects_from_resources(
                        doc, sub_res, save_dir, seen_ids, img_count, tx, cancel,
                    );
                }
            }
        }
    }
}

fn collect_page_tree_node(
    doc: &Document,
    node_id: ObjectId,
    visited: &mut HashSet<ObjectId>,
    pages: &mut Vec<ObjectId>,
) {
    if !visited.insert(node_id) {
        return;
    }
    let Ok(dict) = doc.get_dictionary(node_id) else {
        return;
    };

    let is_pages_type = dict
        .get(b"Type")
        .ok()
        .and_then(|o| resolve_object(doc, o))
        .and_then(|o| o.as_name().ok())
        == Some(b"Pages");

    if let Ok(kids_obj) = dict.get(b"Kids") {
        if let Some(Object::Array(kids)) = resolve_object(doc, kids_obj) {
            for kid in kids {
                if let Ok(kid_id) = kid.as_reference() {
                    collect_page_tree_node(doc, kid_id, visited, pages);
                }
            }
            return;
        }
    }

    if !is_pages_type {
        pages.push(node_id);
    }
}

fn collect_page_ids(doc: &Document) -> Vec<ObjectId> {
    let mut pages = Vec::new();
    let Ok(catalog) = doc.catalog() else {
        return pages;
    };
    let Ok(pages_obj) = catalog.get(b"Pages") else {
        return pages;
    };
    let Ok(pages_root_id) = pages_obj.as_reference() else {
        return pages;
    };
    let mut visited = HashSet::new();
    collect_page_tree_node(doc, pages_root_id, &mut visited, &mut pages);
    pages
}

fn collect_page_resource_dicts<'a>(doc: &'a Document, page_id: ObjectId) -> Vec<&'a Dictionary> {
    let mut out = Vec::new();
    let mut seen_res_ptrs = HashSet::new();
    let mut visited_nodes = HashSet::new();
    let mut current = Some(page_id);

    while let Some(node_id) = current {
        if !visited_nodes.insert(node_id) {
            break;
        }
        let Ok(node_dict) = doc.get_dictionary(node_id) else {
            break;
        };
        if let Ok(res_obj) = node_dict.get(b"Resources") {
            if let Some(res_dict) = resolve_dict(doc, res_obj) {
                let ptr = res_dict as *const Dictionary as usize;
                if seen_res_ptrs.insert(ptr) {
                    out.push(res_dict);
                }
            }
        }
        current = node_dict
            .get(b"Parent")
            .ok()
            .and_then(|p| p.as_reference().ok());
    }

    out
}

fn collect_fallback_image_objects(
    doc: &Document,
    save_dir: &Path,
    seen_ids: &mut HashSet<ObjectId>,
    img_count: &mut usize,
    tx: &UnboundedSender<WorkerEvent>,
    cancel: &AtomicBool,
) {
    let mut mask_ids = HashSet::new();
    for obj in doc.objects.values() {
        if let Object::Stream(stream) = obj {
            for key in [b"SMask".as_slice(), b"Mask".as_slice()] {
                if let Ok(Object::Reference(id)) = stream.dict.get(key) {
                    mask_ids.insert(*id);
                }
            }
        }
    }

    let ordered_ids: BTreeSet<ObjectId> = doc.objects.keys().copied().collect();
    for obj_id in ordered_ids {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if mask_ids.contains(&obj_id) || !seen_ids.insert(obj_id) {
            continue;
        }
        let Some(Object::Stream(stream)) = doc.objects.get(&obj_id) else {
            continue;
        };
        let subtype = stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| resolve_object(doc, o))
            .and_then(|o| o.as_name().ok())
            .unwrap_or(b"");
        if subtype == b"Image" {
            match try_extract_pdf_image_stream(doc, stream, save_dir, *img_count + 1) {
                Ok(Some(_path)) => {
                    *img_count += 1;
                }
                Ok(None) => {}
                Err(reason) => {
                    let _ = tx.send(WorkerEvent::Log(
                        LogLevel::Debug,
                        format!("  └ 일부 이미지 스킵 ({:?}): {reason}", obj_id),
                    ));
                }
            }
        }
    }
}

fn extract_from_pdf(
    file_path: &Path,
    output_root: &Path,
    tx: &UnboundedSender<WorkerEvent>,
    cancel: &AtomicBool,
) -> Result<usize, String> {
    let doc = Document::load(file_path).map_err(|e| format!("PDF 열기 실패: {e}"))?;
    let stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pdf_images");
    let save_dir = output_root.join(stem);
    fs::create_dir_all(&save_dir).map_err(|e| format!("출력 폴더 생성 실패: {e}"))?;

    let mut seen_ids = HashSet::new();
    let mut img_count = 0usize;

    let pages = collect_page_ids(&doc);
    if pages.is_empty() {
        collect_fallback_image_objects(
            &doc,
            &save_dir,
            &mut seen_ids,
            &mut img_count,
            tx,
            cancel,
        );
    } else {
        for page_id in pages {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            for res_dict in collect_page_resource_dicts(&doc, page_id) {
                collect_xobjects_from_resources(
                    &doc,
                    res_dict,
                    &save_dir,
                    &mut seen_ids,
                    &mut img_count,
                    tx,
                    cancel,
                );
            }
        }
    }

    Ok(img_count)
}

pub async fn extract_images_batch(
    file_paths: Vec<PathBuf>,
    output_root: PathBuf,
    tx: UnboundedSender<WorkerEvent>,
    cancel: Arc<AtomicBool>,
) {
    let _ = fs::create_dir_all(&output_root);
    let total = file_paths.len();
    let mut total_images = 0usize;

    for (idx, path) in file_paths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        let _ = tx.send(WorkerEvent::Log(
            LogLevel::Info,
            format!("[{}/{}] 처리 중: {filename}", idx + 1, total),
        ));
        let _ = tx.send(WorkerEvent::ImageExtractProgress {
            current: idx,
            total,
        });

        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        let path_clone = path.clone();
        let out_clone = output_root.clone();
        let tx_clone = tx.clone();
        let cancel_clone = cancel.clone();
        let filename_clone = filename.clone();

        let res = tokio::task::spawn_blocking(move || match ext.as_str() {
            "pdf" => extract_from_pdf(&path_clone, &out_clone, &tx_clone, &cancel_clone)
                .map(|n| ("PDF", n)),
            "docx" => extract_from_docx(&path_clone, &out_clone, &cancel_clone)
                .map(|n| ("DOCX", n)),
            _ => Err(format!("지원하지 않는 형식: {filename_clone}")),
        })
        .await;

        match res {
            Ok(Ok((kind, count))) => {
                total_images += count;
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Success,
                    format!("  └ {kind} 완료: {count}장 추출됨"),
                ));
            }
            Ok(Err(e)) => {
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Error,
                    format!("  └ [오류] {filename} 처리 실패: {e}"),
                ));
            }
            Err(e) => {
                let _ = tx.send(WorkerEvent::Log(
                    LogLevel::Error,
                    format!("  └ [오류] 작업 스레드 실패: {e}"),
                ));
            }
        }
    }

    let cancelled = cancel.load(Ordering::Relaxed);
    let _ = tx.send(WorkerEvent::ImageExtractProgress {
        current: total,
        total,
    });
    let _ = tx.send(WorkerEvent::ImageExtractFinished {
        total_images,
        cancelled,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn test_sort_docx_media_paths_numeric() {
        let mut list = vec![
            "word/media/image10.png".to_string(),
            "word/media/image2.png".to_string(),
            "word/media/image1.jpg".to_string(),
        ];
        sort_docx_media_paths(&mut list);
        assert_eq!(
            list,
            vec![
                "word/media/image1.jpg",
                "word/media/image2.png",
                "word/media/image10.png"
            ]
        );
    }

    #[test]
    fn test_extract_from_docx_roundtrip() {
        let dir = std::env::temp_dir().join(format!("kindle_docx_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let docx_path = dir.join("sample.docx");
        {
            let file = File::create(&docx_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            zip.start_file("word/media/image2.png", opts).unwrap();
            zip.write_all(b"PNG2").unwrap();
            zip.start_file("word/media/image1.jpg", opts).unwrap();
            zip.write_all(b"JPG1").unwrap();
            zip.finish().unwrap();
        }

        let out_dir = dir.join("out");
        let cancel = AtomicBool::new(false);
        let count = extract_from_docx(&docx_path, &out_dir, &cancel).unwrap();
        assert_eq!(count, 2);
        assert_eq!(fs::read(out_dir.join("sample").join("image_1.jpg")).unwrap(), b"JPG1");
        assert_eq!(fs::read(out_dir.join("sample").join("image_2.png")).unwrap(), b"PNG2");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_extract_from_pdf_indirect_kids_and_resources() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use lopdf::dictionary;

        let dir = std::env::temp_dir().join(format!("kindle_pdf_ind_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut doc = Document::with_version("1.4");

        let fake_jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0xFF, 0xD9];
        let jpg_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 1,
                "Height" => 1,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            fake_jpeg.clone(),
        ));

        let rgb_pixels = [255u8, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&rgb_pixels).unwrap();
        let compressed_rgb = enc.finish().unwrap();
        let png_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 2,
                "Height" => 2,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "FlateDecode",
            },
            compressed_rgb,
        ));

        let res_id = doc.add_object(dictionary! {
            "XObject" => dictionary! {
                "ImJpg" => jpg_id,
                "ImRgb" => png_id,
            }
        });
        let contents_id = doc.add_object(Stream::new(dictionary! {}, Vec::new()));

        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Resources" => res_id,
            "Contents" => contents_id,
        });
        let kids_arr_id = doc.add_object(Object::Array(vec![page_id.into()]));
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Count" => 1,
                "Kids" => kids_arr_id,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);

        let pdf_path = dir.join("indirect.pdf");
        doc.save(&pdf_path).unwrap();

        let out_dir = dir.join("out");
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let cancel = AtomicBool::new(false);
        let count = extract_from_pdf(&pdf_path, &out_dir, &tx, &cancel).unwrap();
        assert_eq!(count, 2);

        let extracted_files: Vec<PathBuf> = fs::read_dir(out_dir.join("indirect"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        let jpg_out = extracted_files
            .iter()
            .find(|p| p.extension().and_then(|s| s.to_str()) == Some("jpg"))
            .expect("missing jpg");
        let png_out = extracted_files
            .iter()
            .find(|p| p.extension().and_then(|s| s.to_str()) == Some("png"))
            .expect("missing png");
        assert_eq!(fs::read(jpg_out).unwrap(), fake_jpeg);
        assert_eq!(&fs::read(png_out).unwrap()[..4], b"\x89PNG");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_extract_from_pdf_nested_form_xobject() {
        use lopdf::dictionary;

        let dir = std::env::temp_dir().join(format!("kindle_pdf_form_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut doc = Document::with_version("1.4");
        let fake_jpeg = vec![0xFF, 0xD8, 0xFF, 0xD9];
        let img_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 1,
                "Height" => 1,
                "ColorSpace" => "DeviceGray",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            fake_jpeg.clone(),
        ));
        let form_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Form",
                "Resources" => dictionary! {
                    "XObject" => dictionary! {
                        "NestedImg" => img_id,
                    }
                },
            },
            b"/NestedImg Do".to_vec(),
        ));
        let pages_id = doc.new_object_id();
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
            "Resources" => dictionary! {
                "XObject" => dictionary! {
                    "Fm1" => form_id,
                }
            },
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Count" => 1,
                "Kids" => vec![page_id.into()],
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);

        let pdf_path = dir.join("nested_form.pdf");
        doc.save(&pdf_path).unwrap();

        let out_dir = dir.join("out");
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let cancel = AtomicBool::new(false);
        let count = extract_from_pdf(&pdf_path, &out_dir, &tx, &cancel).unwrap();
        assert_eq!(count, 1);
        assert_eq!(
            fs::read(out_dir.join("nested_form").join("image_1.jpg")).unwrap(),
            fake_jpeg
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
