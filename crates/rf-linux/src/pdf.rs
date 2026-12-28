//! PDF pages on Linux: the Windows build's `look::pdf` (Windows.Data.Pdf) with `hayro`, a PDF renderer in Rust (Apache-2.0 or MIT),
//! so that a PDF shows on every distribution without poppler or a thumbnailer being installed.
//!
//! Rendering blocks: use a worker thread, never the UI thread.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use crate::thumbs::Bgra;

/// Widest page we render for the screen (physical pixels); wider requests are capped.
pub const MAX_WIDTH: u32 = 4096;

/// Widest page drawn to be saved as a picture; the converter keeps the total pixels within a budget of its own.
pub const MAX_EXPORT_WIDTH: u32 = 16_384;

/// The most pixels one page has, whatever its shape (a page can be 1 pt wide and 14 400 pt high).
const MAX_PIXELS: f64 = 100_000_000.;

/// A PDF is read into memory whole: one larger than this is not opened.
const MAX_BYTES: u64 = 1 << 30;

/// Points (1/72 inch) to device-independent pixels (1/96 inch).
const DIP: f32 = 96. / 72.;

/// Why a PDF can't be shown.
#[derive(Debug, PartialEq, Eq)]
pub enum PdfError {
    /// Protected with a password.
    Password,
    /// Not readable as a PDF (damaged, or not a PDF).
    Unreadable,
}

impl std::fmt::Display for PdfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PdfError::Password => "the PDF is protected with a password",
            PdfError::Unreadable => "the file can't be read as a PDF",
        })
    }
}

impl std::error::Error for PdfError {}

/// Windows' engine keeps a process from ending on some graphics cards; ours holds nothing, so there is nothing to do.
pub fn end_process_after_use(_code: i32) {}

/// An open PDF.
pub struct Pdf {
    doc: hayro::hayro_syntax::Pdf,
}

/// A damaged file may trip an assertion inside the parser: that is an unreadable PDF, not the end of the worker.
fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, PdfError> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|_| PdfError::Unreadable)
}

impl Pdf {
    pub fn open(path: &Path, password: Option<&str>) -> anyhow::Result<Pdf> {
        anyhow::ensure!(std::fs::metadata(path)?.len() <= MAX_BYTES, "the PDF is too large to preview");
        let bytes = std::fs::read(path)?;
        let opened = guarded(|| {
            let doc = match password {
                Some(p) => hayro::hayro_syntax::Pdf::new_with_password(bytes, p),
                None => hayro::hayro_syntax::Pdf::new(bytes),
            };
            // (the pages are read here, so that a damaged page tree is found out now)
            doc.inspect(|d| {
                let _ = d.pages().len();
            })
        })?;
        match opened {
            Ok(doc) => Ok(Pdf { doc }),
            Err(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => Err(PdfError::Password.into()),
            Err(_) => Err(PdfError::Unreadable.into()),
        }
    }

    pub fn page_count(&self) -> u32 {
        self.doc.pages().len() as u32
    }

    fn page(&self, index: u32) -> anyhow::Result<&hayro::hayro_syntax::page::Page<'_>> {
        self.doc.pages().get(index as usize).ok_or_else(|| anyhow::anyhow!("the PDF has no page {}", index + 1))
    }

    /// Page size in DIPs (1/96 inch), as the page is shown (rotation applied).
    pub fn page_size(&self, index: u32) -> anyhow::Result<(f32, f32)> {
        let (w, h) = self.page(index)?.render_dimensions();
        anyhow::ensure!(w.is_finite() && h.is_finite() && w > 0. && h > 0., "the page has no size");
        Ok((w * DIP, h * DIP))
    }

    /// Renders page `index` (0-based) `width` pixels wide, on white.
    pub fn render(&self, index: u32, width: u32) -> anyhow::Result<Bgra> {
        self.render_up_to(index, width, MAX_WIDTH)
    }

    /// [`render`](Self::render) with another widest width: pictures made from the pages ([`MAX_EXPORT_WIDTH`]).
    pub fn render_up_to(&self, index: u32, width: u32, widest: u32) -> anyhow::Result<Bgra> {
        let (w_dip, h_dip) = self.page_size(index)?;
        let (w, h) = (f64::from(w_dip / DIP), f64::from(h_dip / DIP));
        let mut scale = f64::from(width.clamp(16, widest)) / w;
        // both sides fit the renderer's 16-bit sizes, the whole within the budget
        scale = scale.min(f64::from(u16::MAX) / w.max(h)).min((MAX_PIXELS / (w * h)).sqrt());
        // (the renderer cuts the size off after the point: a whole pixel is aimed at from just above it)
        let whole = |v: f64| ((v.round().max(1.) + 0.01) / (v / scale)) as f32;
        let settings = PixmapSettings { x_scale: whole(w * scale), y_scale: whole(h * scale), bg_color: WHITE };
        let page = self.page(index)?;
        let pixmap = guarded(|| hayro::render(page, &RenderCache::new(), &InterpreterSettings::default(), &RenderSettings::default(), &settings))?;
        let (width, height) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
        anyhow::ensure!(width > 0 && height > 0, "the page is empty");
        // on white everything is opaque: premultiplied and straight are the same
        let data = pixmap.data().iter().flat_map(|p| [p.b, p.g, p.r, 255]).collect();
        Ok(Bgra { width, height, data })
    }
}

/// The first page, `size` pixels on its longer side: a PDF's thumbnail.
pub fn thumbnail(path: &Path, size: u32) -> Option<image::RgbaImage> {
    let pdf = Pdf::open(path, None).ok()?;
    let (w, h) = pdf.page_size(0).ok()?;
    let page = pdf.render(0, (size as f32 * (w / h).min(1.)).ceil() as u32).ok()?;
    let mut rgba = page.data;
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    image::RgbaImage::from_raw(page.width, page.height, rgba)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A PDF of `pages` pages, 200 x 100 pt, each with a blue rectangle on it.
    pub(crate) fn tiny_pdf(path: &Path, pages: usize) {
        let content = "0 0 1 rg 20 20 160 60 re f";
        let kids: String = (0..pages).map(|i| format!("{} 0 R ", i + 4)).collect();
        let mut objs = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        ];
        objs.extend((0..pages).map(|_| "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 3 0 R >>".to_string()));
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
        }
        let xref = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
        for o in offsets {
            out.push_str(&format!("{o:010} 00000 n \n"));
        }
        out.push_str(&format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1));
        std::fs::write(path, out).unwrap();
    }

    pub(crate) fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rf-pdf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_page_is_drawn_at_the_width_asked_for() {
        let d = scratch("render");
        let p = d.join("a.pdf");
        tiny_pdf(&p, 3);
        let pdf = Pdf::open(&p, None).unwrap();
        assert_eq!(pdf.page_count(), 3);
        let (w, h) = pdf.page_size(0).unwrap();
        assert!((w - 266.67).abs() < 0.1 && (h - 133.33).abs() < 0.1, "{w} x {h}");
        for width in [16, 333, 400, 1001] {
            let img = pdf.render(2, width).unwrap();
            assert_eq!((img.width, img.height), (width, (width as f32 / 2.).round() as u32));
            assert_eq!(img.data.len(), (img.width * img.height * 4) as usize);
        }
        let img = pdf.render(0, 400).unwrap();
        let at = |x: u32, y: u32| &img.data[((y * img.width + x) * 4) as usize..][..4];
        assert_eq!(at(200, 100), &[255, 0, 0, 255], "blue in the middle, as BGRA");
        assert_eq!(at(5, 5), &[255, 255, 255, 255], "white paper around it");
        assert!(pdf.render(3, 100).is_err());
        let t = thumbnail(&p, 128).unwrap();
        assert_eq!(t.dimensions(), (128, 64));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_is_no_pdf_says_so() {
        let d = scratch("broken");
        for (name, bytes) in [("empty.pdf", &b""[..]), ("short.pdf", b"hi"), ("head.pdf", b"%PDF-1.4 broken")] {
            let p = d.join(name);
            std::fs::write(&p, bytes).unwrap();
            let Err(e) = Pdf::open(&p, None) else { panic!("{name} opened") };
            assert_eq!(e.downcast_ref::<PdfError>(), Some(&PdfError::Unreadable), "{name}");
            assert!(thumbnail(&p, 64).is_none());
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
