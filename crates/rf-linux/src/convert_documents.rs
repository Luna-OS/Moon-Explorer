//! Pictures into a PDF on Linux: the Windows build's `convert_documents` (crates/rf-win/src/convert_documents.rs) with the
//! pictures read by the `image` crate, upright as their EXIF asks, instead of Windows' decoders. The PDF itself is written by
//! `rf_convert::PicturePdf`, as there, and nothing is ever replaced (`rf_convert::write_new`). The pages of a PDF
//! become pictures through our own renderer (`pdf`).
//!
//! Runs on a worker thread: decoding blocks.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use rf_convert::{Picture, PictureFormat, PictureOptions};

use crate::convert::Outcome;

/// Pictures a PDF keeps pixel for pixel: the formats that are lossless themselves. A photograph is stored as a JPEG of the
/// quality asked for, as on Windows, so a hundred photographs do not make a gigabyte.
fn kept_lossless(ext: &str) -> bool {
    !(matches!(ext, "jpg" | "jpeg" | "jpe" | "jfif" | "webp" | "heic" | "heif" | "avif" | "jxl") || rf_convert::is_camera_raw(ext))
}

/// One picture decoded, upright, as 8-bit RGBA.
fn decode_rgba(source: &Path) -> anyhow::Result<(u32, u32, Vec<u8>)> {
    let img = crate::thumbnails::open_oriented(source)?;
    let (w, h) = img.dimensions();
    Ok((w, h, img.into_raw()))
}

/// What became of a set of pictures written into one PDF.
pub struct PdfMade {
    pub path: PathBuf,
    /// Pictures that could not be read and are not in the PDF, with why.
    pub skipped: Vec<(PathBuf, String)>,
    /// Pictures in the PDF.
    pub pages: usize,
}

/// What became of one PDF turned into pictures.
pub struct PagesOutcome {
    pub source: PathBuf,
    pub result: anyhow::Result<Vec<PathBuf>>,
}

/// `sources` (in the name order of the selection) written as the pages of ONE PDF in the first picture's folder, named after
/// that folder (or the one picture). A picture that cannot be read is skipped and said in `skipped`; the PDF is made of the
/// others. `None` when cancelled before anything was written.
pub fn pictures_to_pdf(
    sources: &[PathBuf],
    options: &PictureOptions,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u32, u32, &str) + Sync),
) -> anyhow::Result<Option<PdfMade>> {
    let mut ordered: Vec<&PathBuf> = sources.iter().collect();
    ordered.sort_by(|a, b| rf_convert::natural_cmp(&a.file_name().unwrap_or_default().to_string_lossy(), &b.file_name().unwrap_or_default().to_string_lossy()));
    let first = ordered.first().ok_or_else(|| anyhow::anyhow!("no pictures given"))?;
    let dir = first.parent().ok_or_else(|| anyhow::anyhow!("{} has no folder", first.display()))?;
    let total = ordered.len() as u32;
    let mut pdf = rf_convert::PicturePdf::new();
    let mut skipped = Vec::new();
    for (i, source) in ordered.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let lossless = kept_lossless(&rf_convert::ext_of(source));
        // (a decoder that panics ends this picture, not the conversion)
        let added = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (w, h, rgba) = decode_rgba(source)?;
            // a see-through photograph is flattened by the JPEG path itself; a huge lossless one would make a huge file
            let lossless = lossless && (w as u64 * h as u64) <= 24_000_000;
            pdf.add(&rgba, w, h, lossless, options.quality)
        }))
        .unwrap_or_else(|_| Err(anyhow::anyhow!("the file could not be read as a picture")));
        if let Err(e) = added {
            skipped.push(((*source).clone(), format!("{e:#}")));
        }
        progress(i as u32 + 1, total, &name);
    }
    anyhow::ensure!(!pdf.is_empty(), "none of the pictures could be read{}", skipped.first().map(|(_, why)| format!(" ({why})")).unwrap_or_default());
    let pages = pdf.len();
    // the name: the one picture's, else the folder's
    let stem = if sources.len() == 1 {
        first.file_stem().map(|s| s.to_string_lossy().into_owned())
    } else {
        dir.file_name().map(|s| s.to_string_lossy().into_owned())
    }
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "pictures".into()));
    let bytes = pdf.finish(&stem);
    let path = rf_convert::write_new(dir, &format!("{stem}.pdf"), &bytes)?;
    Ok(Some(PdfMade { path, skipped, pages }))
}

/// Each picture of `sources` as a PDF of its own next to it.
pub fn pictures_to_pdfs(sources: &[PathBuf], options: &PictureOptions, cancel: &AtomicBool, progress: &(dyn Fn(u32, u32, &str) + Sync)) -> Vec<Outcome> {
    let total = sources.len() as u32;
    let mut out = Vec::new();
    for (i, source) in sources.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let result = pictures_to_pdf(std::slice::from_ref(source), options, cancel, &|_, _, _| {})
            .and_then(|made| made.map(|m| m.path).ok_or_else(|| anyhow::anyhow!("cancelled")));
        let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(Outcome { source: source.clone(), result });
        progress(i as u32 + 1, total, &name);
    }
    out
}

/// The most pixels wide a page is rendered for a picture, whatever the dots an inch asked for.
const MAX_PAGE_WIDTH: u32 = crate::look::pdf::MAX_EXPORT_WIDTH;

/// The most pixels in all one page picture has (100 million: 400 MB as RGBA while it is made). A bigger page or dpi is drawn smaller.
const MAX_PAGE_PIXELS: u64 = 100_000_000;

/// How wide a page of `w_dip` x `h_dip` (device-independent pixels, 96 to the inch) is drawn at `dpi` dots an inch: the size the dots
/// ask for, brought down to [`MAX_PAGE_WIDTH`] and then until the picture has no more than [`MAX_PAGE_PIXELS`] pixels, so that a
/// request for more than the machine can hold gives the biggest picture it can instead of none (issue 3407). Pure.
fn page_width_for(w_dip: f32, h_dip: f32, dpi: u32) -> u32 {
    let scale = dpi as f32 / 96.0;
    let mut width = (w_dip * scale).round().clamp(16.0, MAX_PAGE_WIDTH as f32);
    let height = (h_dip * (width / w_dip.max(1.0))).max(1.0);
    let pixels = f64::from(width) * f64::from(height);
    if pixels > MAX_PAGE_PIXELS as f64 {
        width = (f64::from(width) * (MAX_PAGE_PIXELS as f64 / pixels).sqrt()).floor() as f32;
    }
    width.max(16.0) as u32
}

/// The pages of each PDF of `sources` as pictures of `format`, one file a page, next to the PDF (`name-01.png`, `name-02.png`…).
/// `dpi` is the resolution the pages are drawn at (150 reads well on screen and in print); `options.max_side` can make them smaller
/// still. A PDF with a password, or one that cannot be read, is an error for that file; the others go on.
pub fn pdf_pages(
    sources: &[PathBuf],
    format: PictureFormat,
    options: &PictureOptions,
    dpi: u32,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u32, u32, &str) + Sync),
) -> Vec<PagesOutcome> {
    // open every PDF first: the work is told in pages, and a file that cannot be opened is said at once
    let mut opened: Vec<(PathBuf, anyhow::Result<crate::look::pdf::Pdf>)> = sources.iter().map(|s| (s.clone(), crate::look::pdf::Pdf::open(s, None))).collect();
    let total: u32 = opened.iter().map(|(_, p)| p.as_ref().map_or(0, |p| p.page_count())).sum::<u32>().max(1);
    let mut done = 0u32;
    let mut out = Vec::new();
    for (source, pdf) in opened.drain(..) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let result = pdf.and_then(|pdf| {
            let count = pdf.page_count();
            anyhow::ensure!(count > 0, "the PDF has no pages");
            let dir = source.parent().ok_or_else(|| anyhow::anyhow!("{} has no folder", source.display()))?;
            let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "page".into());
            let digits = count.to_string().len().max(2);
            let mut made = Vec::new();
            for i in 0..count {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let (w_dip, h_dip) = pdf.page_size(i)?;
                let width = page_width_for(w_dip, h_dip, dpi);
                let page = pdf.render_up_to(i, width, MAX_PAGE_WIDTH)?;
                let mut rgba = page.data;
                for px in rgba.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                let bytes = rf_convert::encode_picture(Picture { width: page.width, height: page.height, rgba: &rgba }, format, options)?;
                drop(rgba);
                made.push(rf_convert::write_new(dir, &format!("{stem}-{:0digits$}.{}", i + 1, format.ext()), &bytes)?);
                done += 1;
                progress(done, total, &name);
            }
            Ok(made)
        });
        out.push(PagesOutcome { source, result });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-topdf-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn picture(path: &Path, w: u32, h: u32) {
        image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30])).save(path).unwrap();
    }

    #[test]
    fn pictures_become_the_pages_of_one_pdf_named_after_their_folder() {
        let d = folder("one");
        picture(&d.join("b.png"), 40, 30);
        picture(&d.join("a.jpg"), 30, 40);
        std::fs::write(d.join("broken.png"), b"not a picture").unwrap();
        let sources = vec![d.join("b.png"), d.join("broken.png"), d.join("a.jpg")];
        let made = pictures_to_pdf(&sources, &PictureOptions::default(), &AtomicBool::new(false), &|_, _, _| {}).unwrap().unwrap();
        assert_eq!(made.pages, 2);
        assert_eq!(made.skipped.len(), 1);
        assert_eq!(made.skipped[0].0, d.join("broken.png"));
        let name = d.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(made.path, d.join(format!("{name}.pdf")));
        assert!(std::fs::read(&made.path).unwrap().starts_with(b"%PDF"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn each_picture_can_be_a_pdf_of_its_own_and_nothing_is_replaced() {
        let d = folder("each");
        picture(&d.join("x.png"), 10, 10);
        std::fs::write(d.join("x.pdf"), b"already here").unwrap();
        let out = pictures_to_pdfs(&[d.join("x.png")], &PictureOptions::default(), &AtomicBool::new(false), &|_, _, _| {});
        let made = out[0].result.as_ref().unwrap();
        assert_ne!(made, &d.join("x.pdf"));
        assert_eq!(std::fs::read(d.join("x.pdf")).unwrap(), b"already here");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_cancelled_conversion_writes_nothing() {
        let d = folder("cancel");
        picture(&d.join("x.png"), 10, 10);
        let made = pictures_to_pdf(&[d.join("x.png")], &PictureOptions::default(), &AtomicBool::new(true), &|_, _, _| {}).unwrap();
        assert!(made.is_none());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_pages_of_a_pdf_become_pictures() {
        let d = crate::pdf::tests::scratch("pages");
        let p = d.join("report.pdf");
        crate::pdf::tests::tiny_pdf(&p, 2);
        let bad = d.join("bad.pdf");
        std::fs::write(&bad, b"%PDF-1.4 broken").unwrap();
        let out = pdf_pages(&[bad, p], PictureFormat::Png, &PictureOptions::default(), 144, &AtomicBool::new(false), &|_, _, _| {});
        assert!(out[0].result.is_err());
        let files = out[1].result.as_ref().unwrap();
        assert_eq!(files, &[d.join("report-01.png"), d.join("report-02.png")]);
        assert_eq!(image::open(&files[0]).unwrap().into_rgba8().dimensions(), (400, 200), "200 pt at 144 dpi");
        let _ = std::fs::remove_dir_all(&d);
    }
}
