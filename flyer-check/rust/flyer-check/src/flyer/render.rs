//! Cắt ảnh và đọc hình học trang từ kết quả ODL (bản Rust của `flyer/render.py`).
//!
//! Mỗi trang được ODL (PDFBox) render đúng một lần ra PNG; mọi crop cắt từ ảnh đó rồi
//! co về DPI yêu cầu bằng đúng thuật toán LANCZOS của Pillow (`ImagingResample`).

use std::collections::VecDeque;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use crate::geometry::{BBox, Rect};
use crate::odl::OdlDocument;

/// Ảnh trang RGB 8 bit.
#[derive(Debug)]
pub struct PageImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

static PAGE_PIXELS: LazyLock<Mutex<VecDeque<(PathBuf, Arc<PageImage>)>>> = LazyLock::new(|| Mutex::new(VecDeque::new()));

fn decode_png(path: &Path) -> Result<PageImage, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("PNG quá lớn")?];
    let info = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
    let (width, height) = (info.width as usize, info.height as usize);
    let raw = &buffer[..info.buffer_size()];
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("PNG palette chưa được mở rộng".into()),
    };
    let mut data = Vec::with_capacity(width * height * 3);
    for pixel in raw.chunks_exact(channels) {
        match channels {
            1 | 2 => data.extend_from_slice(&[pixel[0]; 3]),
            _ => data.extend_from_slice(&pixel[..3]),
        }
    }
    Ok(PageImage { width, height, data })
}

/// Giải mã ảnh trang một lần cho các crop liên tiếp; giữ tối đa hai trang.
fn page_pixels(path: &Path) -> Result<Arc<PageImage>, String> {
    let mut cache = PAGE_PIXELS.lock().unwrap();
    if let Some((_, image)) = cache.iter().find(|(key, _)| key == path) {
        return Ok(image.clone());
    }
    let image = Arc::new(decode_png(path)?);
    cache.push_back((path.to_path_buf(), image.clone()));
    while cache.len() > 2 {
        cache.pop_front();
    }
    Ok(image)
}

/// Ảnh crop dùng chung cho việc lưu bằng chứng và đo pixel khối xám.
#[derive(Clone, Debug)]
pub struct RasterCrop {
    pub width: usize,
    pub height: usize,
    /// RGB, từng hàng liền nhau.
    pub samples: Vec<u8>,
    pub dpi: f64,
}

impl RasterCrop {
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut encoder = png::Encoder::new(BufWriter::new(file), self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        // Pillow ghi pHYs theo điểm ảnh trên mét, làm tròn.
        let ppm = (self.dpi / 0.0254 + 0.5) as u32;
        encoder.set_pixel_dims(Some(png::PixelDimensions { xppu: ppm, yppu: ppm, unit: png::Unit::Meter }));
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&self.samples).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())
    }
}

pub fn page_rect(document: &OdlDocument, page_no: i64) -> Result<Rect, String> {
    let page = document.page(page_no).map_err(|e| e.to_string())?;
    Ok(Rect::new(0.0, 0.0, page.width, page.height))
}

/// `Image.crop(box)`: vùng ngoài ảnh được tô 0 như Pillow.
fn crop(image: &PageImage, x0: i64, y0: i64, x1: i64, y1: i64) -> (usize, usize, Vec<u8>) {
    let width = (x1 - x0).max(0) as usize;
    let height = (y1 - y0).max(0) as usize;
    let mut out = vec![0u8; width * height * 3];
    for row in 0..height {
        let y = y0 + row as i64;
        if y < 0 || y >= image.height as i64 {
            continue;
        }
        for col in 0..width {
            let x = x0 + col as i64;
            if x < 0 || x >= image.width as i64 {
                continue;
            }
            let src = (y as usize * image.width + x as usize) * 3;
            let dst = (row * width + col) * 3;
            out[dst..dst + 3].copy_from_slice(&image.data[src..src + 3]);
        }
    }
    (width, height, out)
}

// --- Pillow `Resample.c`, bộ lọc LANCZOS, ảnh 8 bit -----------------------------------

const PRECISION_BITS: u32 = 32 - 8 - 2;

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    let x = x * std::f64::consts::PI;
    x.sin() / x
}

fn lanczos(x: f64) -> f64 {
    if (-3.0..3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 }
}

/// Hệ số (đã chuẩn hoá về số nguyên cố định) và biên cho một trục.
fn coefficients(in_size: usize, out_size: usize) -> (usize, Vec<(usize, usize)>, Vec<i32>) {
    let scale = in_size as f64 / out_size as f64;
    let filterscale = scale.max(1.0);
    let support = 3.0 * filterscale;
    let ksize = support.ceil() as usize * 2 + 1;
    let mut bounds = Vec::with_capacity(out_size);
    let mut kk = vec![0i32; out_size * ksize];
    let ss = 1.0 / filterscale;
    let mut weights = vec![0.0f64; ksize];
    for xx in 0..out_size {
        let center = (xx as f64 + 0.5) * scale;
        let xmin = ((center - support + 0.5) as i64).max(0) as usize;
        let xmax = ((center + support + 0.5) as i64).min(in_size as i64) as usize - xmin;
        let mut ww = 0.0;
        for x in 0..xmax {
            let w = lanczos((x as f64 + xmin as f64 - center + 0.5) * ss);
            weights[x] = w;
            ww += w;
        }
        for x in 0..ksize {
            let w = if x < xmax { if ww != 0.0 { weights[x] / ww } else { weights[x] } } else { 0.0 };
            let fixed = w * f64::from(1u32 << PRECISION_BITS);
            kk[xx * ksize + x] = if w < 0.0 { (-0.5 + fixed) as i32 } else { (0.5 + fixed) as i32 };
        }
        bounds.push((xmin, xmax));
    }
    (ksize, bounds, kk)
}

fn clip8(value: i32) -> u8 {
    (value >> PRECISION_BITS).clamp(0, 255) as u8
}

/// `Image.resize((w, h), LANCZOS)` cho ảnh RGB.
pub fn resize_lanczos(width: usize, height: usize, data: &[u8], out_w: usize, out_h: usize) -> Vec<u8> {
    let half = 1i32 << (PRECISION_BITS - 1);
    // Ngang trước, dọc sau — như `ImagingResampleInner`.
    let horizontal = if out_w != width {
        let (ksize, bounds, kk) = coefficients(width, out_w);
        let mut out = vec![0u8; out_w * height * 3];
        for y in 0..height {
            for (xx, &(xmin, xmax)) in bounds.iter().enumerate() {
                let k = &kk[xx * ksize..];
                for c in 0..3 {
                    let mut ss = half;
                    for x in 0..xmax {
                        ss += i32::from(data[(y * width + x + xmin) * 3 + c]) * k[x];
                    }
                    out[(y * out_w + xx) * 3 + c] = clip8(ss);
                }
            }
        }
        out
    } else {
        data.to_vec()
    };
    if out_h == height {
        return horizontal;
    }
    let (ksize, bounds, kk) = coefficients(height, out_h);
    let mut out = vec![0u8; out_w * out_h * 3];
    for (yy, &(ymin, ymax)) in bounds.iter().enumerate() {
        let k = &kk[yy * ksize..];
        for x in 0..out_w {
            for c in 0..3 {
                let mut ss = half;
                for y in 0..ymax {
                    ss += i32::from(horizontal[((y + ymin) * out_w + x) * 3 + c]) * k[y];
                }
                out[(yy * out_w + x) * 3 + c] = clip8(ss);
            }
        }
    }
    out
}

/// Vùng `clip` (point, hệ trên-trái) của trang ở `dpi`, cắt từ ảnh trang ODL.
pub fn render_clip(document: &OdlDocument, page_no: i64, clip: Rect, dpi: f64) -> Result<RasterCrop, String> {
    if dpi <= 0.0 {
        return Err("DPI phải dương".into());
    }
    let render_dpi = document.render_dpi.ok_or("ODL chưa render ảnh trang")?;
    if render_dpi < dpi {
        return Err(format!("Ảnh trang ODL {render_dpi} DPI thấp hơn crop {dpi} DPI"));
    }
    let page = document.page(page_no).map_err(|e| e.to_string())?;
    let image_path = page.image.as_ref().filter(|p| p.is_file()).ok_or(format!("ODL thiếu ảnh trang {page_no}"))?;
    let rect = clip & Rect::new(0.0, 0.0, page.width, page.height);
    if rect.is_empty() {
        return Err("Vùng cắt nằm ngoài trang".into());
    }
    let scale = render_dpi / 72.0;
    let image = page_pixels(image_path)?;
    let (width, height, data) = crop(
        &image,
        (rect.x0 * scale).floor() as i64,
        (rect.y0 * scale).floor() as i64,
        (rect.x1 * scale).ceil() as i64,
        (rect.y1 * scale).ceil() as i64,
    );
    if dpi != render_dpi {
        let ratio = dpi / render_dpi;
        let out_w = (crate::pymath::round_half_even(width as f64 * ratio) as usize).max(1);
        let out_h = (crate::pymath::round_half_even(height as f64 * ratio) as usize).max(1);
        let samples = if out_w == width && out_h == height { data } else { resize_lanczos(width, height, &data, out_w, out_h) };
        return Ok(RasterCrop { width: out_w, height: out_h, samples, dpi });
    }
    Ok(RasterCrop { width, height, samples: data, dpi })
}

/// Một path vector của trang.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub rect: Rect,
    pub fill: Option<[f64; 3]>,
    pub color: Option<[f64; 3]>,
    pub width: f64,
    /// Đoạn thẳng `l`: (x0, y0, x1, y1).
    pub items: Vec<BBox>,
}

pub fn page_drawings(document: &OdlDocument, page_no: i64) -> Result<Vec<Drawing>, String> {
    let page = document.page(page_no).map_err(|e| e.to_string())?;
    Ok(page
        .paths
        .iter()
        .map(|path| Drawing {
            rect: Rect::from_bbox(path.bbox),
            fill: path.fill,
            color: path.stroke,
            width: path.width,
            items: path
                .segments
                .iter()
                .filter(|(op, points)| op == "l" && points.len() >= 4)
                .map(|(_, p)| [p[0], p[1], p[2], p[3]])
                .collect(),
        })
        .collect())
}

/// Bỏ ảnh trang đã giải mã — gọi khi hết một lệnh.
pub fn clear_render_cache() {
    PAGE_PIXELS.lock().unwrap().clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_keeps_flat_color() {
        let data: Vec<u8> = std::iter::repeat_n([180u8, 181, 182], 40 * 30).flatten().collect();
        let out = resize_lanczos(40, 30, &data, 19, 14);
        assert!(out.chunks_exact(3).all(|p| p == [180, 181, 182]));
    }
}
