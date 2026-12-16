//! Single bounded UI-side continuation of the worker pass. This is separate
//! from widget construction: even the final translated option can fail.
use super::*;
use crate::{
    i18n::Arg,
    plugin_ui::{Asset, ImageData, RenderBudget, VText, parse_utc},
};
use iced::widget::svg;
use std::{cell::RefCell, collections::HashMap, sync::Arc};

#[derive(Clone)]
pub(super) enum Art {
    Svg(svg::Handle),
    Raster(image::Handle),
    Icon(Icon),
}
pub(super) struct Prepared<'a> {
    pub n: &'a VNode,
    pub key: u64,
    pub text: String,
    pub title: String,
    pub secondary: String,
    pub time: String,
    pub amount: f32,
    pub level: &'static str,
    pub options: Vec<String>,
    pub slider: Option<[f64; 4]>,
    pub art: Option<Art>,
    pub children: Vec<Self>,
}

/// The immutable table owns the canonical Arc<Asset> identities. Its
/// directory-entry, byte and pixel bounds apply to every cached handle.
pub(super) struct ImageCache {
    table: ImageTable,
    handles: RefCell<HashMap<*const Asset, Art>>,
}

impl ImageCache {
    pub(super) fn new(images: &ImageTable) -> Self {
        Self {
            table: images.clone(),
            handles: RefCell::new(HashMap::new()),
        }
    }

    fn asset(&self, images: &ImageTable, name: &str) -> std::result::Result<Art, DiagKind> {
        fn find<'a>(images: &'a ImageTable, name: &str) -> Option<&'a Asset> {
            images.by_id(name).or_else(|| images.by_path(name))
        }
        let asset = find(&self.table, name).ok_or(DiagKind::UiAsset)?;
        let key = std::ptr::from_ref(asset);
        if !find(images, name).is_some_and(|live| std::ptr::eq(live, asset)) {
            return Err(DiagKind::UiAsset);
        }
        if let Some(handle) = self.handles.borrow().get(&key) {
            return Ok(handle.clone());
        }
        let (w, h) = asset.size();
        let data = asset.materialize()?;
        let handle = match &*data {
            ImageData::Svg(bytes) => Art::Svg(svg::Handle::from_memory(bytes.to_vec())),
            ImageData::Rgba(_) => Art::Raster(image::Handle::from_rgba(
                w,
                h,
                iced::advanced::graphics::core::Bytes::from_owner(SharedPixels(data)),
            )),
        };
        self.handles.borrow_mut().insert(key, handle.clone());
        Ok(handle)
    }
}

struct SharedPixels(Arc<ImageData>);
impl AsRef<[u8]> for SharedPixels {
    fn as_ref(&self) -> &[u8] {
        match &*self.0 {
            ImageData::Rgba(bytes) => bytes,
            ImageData::Svg(_) => unreachable!(),
        }
    }
}

struct Pass<'a> {
    cx: Ctx<'a>,
    budget: RenderBudget,
}

pub(super) fn resolve<'a>(
    root: &'a VNode,
    view: &View,
    cx: Ctx<'a>,
) -> Result<(Prepared<'a>, Option<String>)> {
    let mut pass = Pass {
        cx,
        budget: view.localisation_budget(),
    };
    let stale = if matches!(view, View::Stale(_)) {
        Some(pass.charge(root, cx.l.t("ui-stale-state", &[]))?)
    } else {
        None
    };
    Ok((pass.node(root)?, stale))
}

// Multi-line values supplied by the plugin must not turn a compact row
// into an arbitrarily tall block. Replacing a separator only shrinks text.
fn single_line(text: String) -> String {
    text.replace(['\r', '\n', '\u{2028}', '\u{2029}'], " ")
}

// The reference detail row has a 182 px flexible region, split 11:10.
// Fit the primary label before optional secondary text. Measure actual
// shaped text, not scalar counts. Only shorten strings already charged to
// the shared output budget, including the bytes of the ellipsis.
fn fit_detail(t: &ArcanixTheme, title: &mut String, secondary: &mut String) {
    use iced::advanced::text::{self, Paragraph};
    type P = <iced::Renderer as text::Renderer>::Paragraph;
    let fit = |label: &mut String, role, width: f32| {
        let size = if role == STRONG {
            t.n("font.strong.size") // i18n-ignore: DS font size
        } else {
            t.n("font.body.size") // i18n-ignore: DS font size
        };
        let measure = |content: &str| {
            P::with_text(text::Text {
                content,
                bounds: iced::Size::INFINITE,
                size: iced::Pixels(size),
                font: t.font(role),
                line_height: Default::default(),
                align_x: Default::default(),
                align_y: iced::alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            })
            .min_width()
        };
        let natural = measure(label);
        if natural <= width {
            return Some(natural);
        }
        let mut best = String::new();
        if let Some(mut end) = label.len().checked_sub('…'.len_utf8()) {
            let mut start = 0;
            while start <= end {
                let mid = start + (end - start) / 2;
                let prefix = label[..label.floor_char_boundary(mid)].trim_end();
                let mut candidate = prefix.to_owned();
                candidate.push('…');
                if measure(&candidate) <= width {
                    best = candidate;
                    start = mid + 1;
                } else if mid > 0 {
                    end = mid - 1;
                } else {
                    break;
                }
            }
        }
        *label = best;
        None
    };
    let width = 182. * 11. / 21.;
    if let Some(used) = fit(title, STRONG, width) {
        if !secondary.is_empty() {
            fit(secondary, BODY, width - used);
            if matches!(secondary.as_str(), "…" | " ·…") {
                secondary.clear()
            }
        }
    } else {
        secondary.clear();
    }
}

// Keep the boundary between the two clock units where possible, even
// when bidi isolation prevents the paragraph engine's word fallback.
// 182 px remain for the two flexible columns of the 380 px reference.
fn wrap_duration(t: &ArcanixTheme, mut text: String) -> String {
    use iced::advanced::text::{self, Paragraph};
    let Some(space) = text.find(' ') else {
        return text;
    };
    type P = <iced::Renderer as text::Renderer>::Paragraph;
    let width = 182. * 10. / 21.;
    let paragraph = P::with_text(text::Text {
        content: &text,
        bounds: iced::Size::new(width, f32::INFINITY),
        size: iced::Pixels(t.n("font.body.size")), // i18n-ignore: DS font size
        font: t.font(BODY),
        line_height: Default::default(),
        align_x: Horizontal::Right.into(),
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::Word,
    });
    if paragraph.min_width() > width
        || paragraph.min_height() > paragraph.line_height().to_absolute(paragraph.size()).0 + 0.1
    {
        text.replace_range(space..space + 1, "\n");
    }
    text
}

impl<'a> Pass<'a> {
    fn charge(&mut self, n: &VNode, value: String) -> Result<String> {
        self.budget
            .text(value.len())
            .map_err(|e| n.site.report(e.kind))?;
        Ok(value)
    }

    fn label(&mut self, n: &VNode, name: &str, time: Option<String>) -> Result<String> {
        match n.label(name) {
            None => match time {
                Some(time) => self.charge(n, time),
                None => Ok(String::new()),
            },
            // Paid for by the worker, including evaluated text.
            Some(VText::Lit(value)) => Ok(value.clone()),
            Some(VText::Id { id, args }) => {
                let mut values = Vec::with_capacity(args.len() + 1);
                for (key, value) in args {
                    let arg = match value {
                        Value::String(s) => Arg::S(s.clone()),
                        Value::Number(v) => Arg::N(
                            v.as_f64()
                                .ok_or_else(|| n.site.report(DiagKind::UiFluentArgs))?,
                        ),
                        _ => return Err(n.site.report(DiagKind::UiFluentArgs)),
                    };
                    values.push((key.as_str(), arg));
                }
                if let Some(time) = time {
                    values.push((stringify!(time), Arg::S(time)));
                }
                self.charge(n, self.cx.strings.t(self.cx.l, id, &values))
            }
        }
    }

    fn time(&self, n: &VNode) -> Result<String> {
        let l = self.cx.l;
        if n.props.contains_key(stringify!(timer)) {
            // No shell scheduler or timer RPC in the standalone preview.
            return Ok(l.t("ui-timer-unavailable", &[]));
        }
        let at = n
            .props
            .get(stringify!(at))
            .and_then(Value::as_str)
            .and_then(parse_utc)
            .ok_or_else(|| n.site.report(DiagKind::UiAttributeType))?;
        let future = at.duration_since(self.cx.now).unwrap_or_default();
        let past = self.cx.now.duration_since(at).unwrap_or_default();
        Ok(
            match n.props.get(stringify!(mode)).and_then(Value::as_str) {
                Some(stringify!(ago)) => l.ago(past),
                Some(stringify!(until)) => l.until(future),
                Some(stringify!(duration)) => l.duration(future.max(past)),
                Some(stringify!(countdown)) => l.duration(future),
                _ => return Err(n.site.report(DiagKind::UiAttributeType)),
            },
        )
    }

    fn asset(&self, n: &VNode, name: &str, is_icon: bool) -> Result<Art> {
        if is_icon && let Some(icon) = registry::theme_icon(name) {
            return Ok(Art::Icon(icon));
        }
        // Render disallows paths from dynamic values. The cache resolves
        // the immutable, verified table only, never the filesystem.
        self.cx
            .ui
            .images
            .asset(self.cx.images, name)
            .map_err(|e| n.site.report(e))
    }

    fn node(&mut self, n: &'a VNode) -> Result<Prepared<'a>> {
        let bad = || n.site.report(DiagKind::UiAttributeType);
        let spec = registry::element(n.el)
            .filter(|s| !s.reserved)
            .ok_or_else(bad)?;
        if !spec.accepts_count(n.children.len()) {
            return Err(bad());
        }
        // Never feed a plugin-supplied string directly to the theme map,
        // even for a hand-modified View. Validate dynamic ranges again at
        // the point where f64 and typed options cross into iced.
        for (&key, v) in &n.props {
            let slot = spec.attr(key).ok_or_else(bad)?;
            if !matches!(
                slot.ty,
                registry::AttrType::Icon | registry::AttrType::Image
            ) && !slot.accepts_value(v)
            {
                return Err(bad());
            }
        }
        for a in spec.attrs.iter().filter(|a| a.required) {
            if !n.props.contains_key(a.name) && n.label(a.name).is_none() {
                return Err(bad());
            }
        }
        if let Some(v) = n.props.get(stringify!(value))
            && !spec.accepts_control_value(v, |k| n.props.get(k))
        {
            return Err(bad());
        }
        let prop = |key: &str| n.props.get(key).and_then(Value::as_str);
        let number = |key: &str| n.props.get(key).and_then(Value::as_f64).ok_or_else(bad);
        let l = self.cx.l;
        let level = match prop(stringify!(level)) {
            Some(stringify!(ok)) => "level.ok", // i18n-ignore: DS level class
            Some(stringify!(warn)) => "level.warn", // i18n-ignore: DS level class
            Some(stringify!(critical)) => "level.critical", // i18n-ignore: DS level class
            Some(stringify!(neutral)) => "level.neutral", // i18n-ignore: DS level class
            Some(stringify!(accent)) | None => stringify!(accent),
            _ => return Err(bad()),
        };
        let mut p = Prepared {
            n,
            key: self.cx.state.iced_key(&n.id).ok_or_else(bad)?,
            level,
            amount: n
                .props
                .get(stringify!(amount))
                .and_then(Value::as_f64)
                .unwrap_or_default() as f32,
            text: String::new(),
            time: String::new(),
            title: String::new(),
            secondary: String::new(),
            options: Vec::new(),
            slider: None,
            art: None,
            children: Vec::with_capacity(n.children.len()),
        };
        let asset = match n.el {
            stringify!(image) => Some((prop(stringify!(src)).ok_or_else(bad)?, false)),
            stringify!(icon) => Some((prop(stringify!(name)).ok_or_else(bad)?, true)),
            stringify!(button) => prop(stringify!(icon)).map(|name| (name, true)),
            stringify!(detail) => Some((prop(stringify!(tile)).ok_or_else(bad)?, false)),
            _ => None,
        };
        if let Some((name, icon)) = asset {
            p.art = Some(self.asset(n, name, icon)?)
        }

        match n.el {
            stringify!(time) => p.text = self.label(n, stringify!(text), Some(self.time(n)?))?,
            stringify!(value) => {
                let value = number(stringify!(number))?;
                let text = if prop(stringify!(format)) == Some(stringify!(percent)) {
                    l.number(PERCENT, value, 0)
                } else {
                    l.n(value, if value.fract() == 0. { 0 } else { 2 })
                };
                p.text = self.charge(n, text)?;
            }
            stringify!(detail) | stringify!(meter) => {
                let amount = number(stringify!(amount))?;
                p.text = self.charge(n, l.number(PERCENT, amount, 0))?;
                if n.el == stringify!(detail) {
                    p.title = single_line(self.label(n, stringify!(title), None)?);
                    p.secondary = single_line(self.label(n, stringify!(secondary), None)?);
                    if !p.secondary.is_empty() {
                        self.budget
                            .text(" · ".len())
                            .map_err(|e| n.site.report(e.kind))?;
                        p.secondary.insert_str(0, " · ");
                    }
                    fit_detail(self.cx.theme, &mut p.title, &mut p.secondary);
                    let reset = prop(stringify!(reset))
                        .and_then(parse_utc)
                        .ok_or_else(bad)?;
                    let duration =
                        l.duration(reset.duration_since(self.cx.now).unwrap_or_default());
                    p.time = wrap_duration(self.cx.theme, self.charge(n, duration)?);
                } else {
                    p.title = self.label(n, stringify!(label), None)?;
                    p.secondary = self.label(n, stringify!(caption), None)?;
                }
            }
            stringify!(segments) | stringify!(select) => {
                let ids = n
                    .props
                    .get(stringify!(labels))
                    .and_then(Value::as_array)
                    .ok_or_else(bad)?;
                for id in ids {
                    let text = self.cx.strings.t(l, id.as_str().ok_or_else(bad)?, &[]);
                    p.options.push(self.charge(n, text)?);
                }
            }
            stringify!(slider) => {
                let lo = number(stringify!(min))?;
                let hi = number(stringify!(max))?;
                let step = number(stringify!(step))?;
                let span = hi - lo;
                let normalized = (step / span).min(1.) as f32;
                if normalized <= 0. || !normalized.recip().is_finite() {
                    return Err(bad());
                }
                p.slider = Some([lo, hi, number(stringify!(value))?, step]);
            }
            stringify!(input) => {
                p.text = if let Some(value) = prop(stringify!(value)) {
                    value.to_owned()
                } else {
                    let value = number(stringify!(value))?;
                    let basis = n
                        .binding
                        .as_ref()
                        .and_then(|b| self.cx.state.local.get(&b.key))
                        .and_then(Value::as_f64)
                        .unwrap_or(value);
                    let draft = (self.cx.state.focus.as_ref() == Some(&n.id))
                        .then(|| {
                            self.cx
                                .state
                                .epoch()
                                .and_then(|epoch| self.cx.ui.draft(&n.id, epoch, basis))
                        })
                        .flatten();
                    self.charge(n, draft.unwrap_or_else(|| value.to_string()))?
                };
            }
            _ => p.text = self.label(n, stringify!(text), None)?,
        }
        for child in &n.children {
            p.children.push(self.node(child)?)
        }
        Ok(p)
    }
}
