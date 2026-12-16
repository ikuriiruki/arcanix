//! Assets are immutable once registered. Only the UI side creates iced handles.
use super::{Report, limits::IMAGE_PIXELS};
use crate::theme::{self, DiagKind, IMAGE_SIDE};
use image::{ImageFormat, ImageReader};
use std::{
    collections::BTreeMap,
    io::Cursor,
    sync::{Arc, OnceLock},
};

#[derive(Default, Clone)]
pub struct ImageTable {
    paths: BTreeMap<String, Arc<Asset>>,
    ids: BTreeMap<String, Arc<Asset>>,
    pixels: u64,
}

pub enum ImageData {
    Rgba(Vec<u8>),
    /// Safe, shared vector source; rasterisation belongs to the sized UI widget.
    Svg(Arc<[u8]>),
}

pub struct Asset {
    bytes: Arc<[u8]>,
    raster: Option<ImageFormat>,
    size: (u32, u32),
    decoded: OnceLock<Result<Arc<ImageData>, DiagKind>>,
}

impl ImageTable {
    /// This is the only lookup available to a data-derived asset name.
    pub fn by_id(&self, id: &str) -> Option<&Asset> {
        self.ids.get(id).map(Arc::as_ref)
    }

    /// For literal paths in markup, not for values supplied by the plugin.
    pub fn by_path(&self, path: &str) -> Option<&Asset> {
        self.paths.get(path).map(Arc::as_ref)
    }

    pub(super) fn register(
        &mut self,
        path: &str,
        id: Option<&str>,
        bytes: Vec<u8>,
    ) -> Result<(), Report> {
        let invalid = || Report::new(DiagKind::UiAsset, path);
        if self.paths.contains_key(path)
            || id.is_some_and(|id| self.ids.keys().any(|k| k.eq_ignore_ascii_case(id)))
        {
            return Err(invalid());
        }
        // i18n-ignore: vector file extension
        let (raster, size) = if path.ends_with(".svg") {
            if bytes.len() as u64 > theme::SVG_LIMIT {
                return Err(Report::new(DiagKind::UiLimit, path));
            }
            theme::safe_svg(&bytes).map_err(|_| invalid())?;
            (None, svg_size(&bytes).ok_or_else(invalid)?)
        } else {
            let format = ImageFormat::from_path(path).map_err(|_| invalid())?;
            if !matches!(
                format,
                ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP
            ) || image::guess_format(&bytes).ok() != Some(format)
            {
                return Err(invalid());
            }
            let size = reader(&bytes, format)
                .into_dimensions()
                .map_err(|_| invalid())?;
            (Some(format), size)
        };
        let (w, h) = size;
        if w == 0 || h == 0 || w > IMAGE_SIDE || h > IMAGE_SIDE {
            return Err(invalid());
        }
        // Reserve the entire package before any caller can request a decode.
        self.pixels = u64::from(w)
            .checked_mul(u64::from(h))
            .and_then(|n| self.pixels.checked_add(n))
            .filter(|&n| n <= IMAGE_PIXELS)
            .ok_or_else(|| Report::new(DiagKind::UiLimit, path))?;
        let asset = Arc::new(Asset {
            bytes: bytes.into(),
            raster,
            size,
            decoded: OnceLock::new(),
        });
        if let Some(id) = id {
            self.ids.insert(id.to_owned(), Arc::clone(&asset));
        }
        self.paths.insert(path.to_owned(), asset);
        Ok(())
    }
}

fn reader(bytes: &[u8], format: ImageFormat) -> ImageReader<Cursor<&[u8]>> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(IMAGE_SIDE);
    limits.max_image_height = Some(IMAGE_SIDE);
    // Up to four 16-bit channels per source pixel.
    limits.max_alloc = Some(IMAGE_PIXELS * 8);
    reader.limits(limits);
    reader
}

impl Asset {
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn is_materialized(&self) -> bool {
        self.decoded.get().is_some()
    }

    pub fn materialize(&self) -> Result<Arc<ImageData>, DiagKind> {
        self.decoded
            .get_or_init(|| {
                let data = if let Some(format) = self.raster {
                    let pixels = reader(&self.bytes, format)
                        .decode()
                        .map_err(|_| DiagKind::UiAsset)?;
                    if (pixels.width(), pixels.height()) != self.size {
                        return Err(DiagKind::UiAsset);
                    }
                    ImageData::Rgba(pixels.into_rgba8().into_raw())
                } else {
                    ImageData::Svg(Arc::clone(&self.bytes))
                };
                Ok(Arc::new(data))
            })
            .clone()
    }
}

fn svg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let doc = roxmltree::Document::parse(std::str::from_utf8(bytes).ok()?).ok()?;
    let root = doc.root_element();
    let mut fallback = None;
    // i18n-ignore: SVG attribute
    if let Some(raw) = root.attribute("viewBox") {
        let mut nums = raw
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<f64>().ok().filter(|x| x.is_finite()));
        let _x = nums.next()??;
        let _y = nums.next()??;
        let w = nums.next()??;
        let h = nums.next()??;
        if nums.next().is_some() || w <= 0.0 || h <= 0.0 {
            return None;
        }
        fallback = Some((w, h));
    }
    let size = |name: &str, default: Option<f64>| -> Option<u32> {
        let n = match root.attribute(name) {
            Some(s) => s.strip_suffix("px").unwrap_or(s).parse::<f64>().ok()?, // i18n-ignore: CSS unit
            None => default?,
        };
        (n > 0.0 && n <= f64::from(IMAGE_SIDE)).then(|| n.ceil() as u32)
    };
    Some((
        size("width", fallback.map(|v| v.0))?, // i18n-ignore: SVG attribute
        size("height", fallback.map(|v| v.1))?, // i18n-ignore: SVG attribute
    ))
}
