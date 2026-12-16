//! UI-thread half of the template renderer. Resolve *all* labels first:
//! exhaustion or a bad asset must not leave a partially interactive window.
mod events;
mod prepare;
mod resources;
#[cfg(test)]
mod tests;

use super::{
    Activation, Effect, FocusKey, ImageTable, Package, PluginStrings, Report, RunContext, VNode,
    View, WindowState, registry,
};
use crate::{
    i18n::Localiser,
    theme::{
        ArcanixTheme, ButtonClass, DiagKind, Icon, Surface,
        gallery::TIME_WIDTH,
        widget::{
            asset_glyph, backdrop, checkbox, detail_press, glyph, option_rows, press, segments,
            slider, toggle,
        },
    },
};
pub use events::UiMsg;
use iced::{
    Alignment, Center, Element,
    Length::{Fill, FillPortion},
    alignment::Horizontal,
    widget::{
        Column, Row, Space, column, container, image, keyed, progress_bar, row, scrollable, text,
        text_input,
    },
};
use prepare::{Art, Prepared};
pub use resources::ViewState;
use serde_json::Value;
use std::time::SystemTime;

type El<'a> = Element<'a, UiMsg, ArcanixTheme>;
type Result<T> = std::result::Result<T, Report>;
const BODY: &str = stringify!(body);
const STRONG: &str = stringify!(strong);
const CAPTION: &str = stringify!(caption);
const SECONDARY: &str = "text.secondary"; // i18n-ignore: DS colour token
const BAR: &str = "size.bar"; // i18n-ignore: DS dimension
const CARD: &str = "space.card"; // i18n-ignore: DS dimension
const PERCENT: &str = "format-percent";

#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub theme: &'a ArcanixTheme,
    pub l: &'a Localiser,
    pub strings: &'a PluginStrings,
    pub images: &'a ImageTable,
    pub state: &'a WindowState,
    pub now: SystemTime,
    pub ui: &'a ViewState,
}

/// The host maps events together with their *source* epoch, never the epoch
/// current at delivery. The host owns the shell frame, scheduler and effects.
pub fn element<'a, M: Clone + 'a>(
    view: &'a View,
    cx: Ctx<'a>,
    map: impl Fn(UiMsg) -> M + Clone + 'a,
) -> Element<'a, M, ArcanixTheme> {
    element_with_report(view, cx, map).0
}

fn element_with_report<'a, M: Clone + 'a>(
    view: &'a View,
    cx: Ctx<'a>,
    map: impl Fn(UiMsg) -> M + Clone + 'a,
) -> (Element<'a, M, ArcanixTheme>, Option<Report>) {
    let t = cx.theme;
    let result = match view {
        View::Loading(_) => Ok(column![skeleton(t), skeleton(t), skeleton(t)]
            .spacing(8)
            .into()),
        View::Error(report) => Err(report.clone()),
        View::Ready(root) | View::Stale(root) => {
            prepare::resolve(root, view, cx).and_then(|(ready, stale)| {
                let body = build(ready, cx, false)?;
                Ok(if let Some(mark) = stale {
                    column![t.text(CAPTION, mark), body].spacing(6).into()
                } else {
                    body
                })
            })
        }
    };
    let (content, report) = match result {
        Ok(content) => (content, None),
        Err(report) => (error_card(cx), Some(report)),
    };
    (events::window(content, cx.ui).map(map), report)
}

/// Live 380 px template body, including insets and surface but no shell chrome.
pub fn panel<'a, M: Clone + 'a>(
    view: &'a View,
    cx: Ctx<'a>,
    map: impl Fn(UiMsg) -> M + Clone + 'a,
) -> Element<'a, M, ArcanixTheme> {
    panel_with_report(view, cx, map).0
}

/// Same panel and the current frame's single error, including failures late
/// in UI preparation. The body stays a fixed shell error card. Hosts can
/// localise the report outside the template area; no stale error is stored.
pub fn panel_with_report<'a, M: Clone + 'a>(
    view: &'a View,
    cx: Ctx<'a>,
    map: impl Fn(UiMsg) -> M + Clone + 'a,
) -> (Element<'a, M, ArcanixTheme>, Option<Report>) {
    let (element, report) = element_with_report(view, cx, map);
    let panel = container(element)
        .class(Surface::Panel)
        .padding(16)
        .width(380)
        .clip(true)
        .into();
    (panel, report)
}

fn error_card(cx: Ctx<'_>) -> El<'static> {
    let t = cx.theme;
    let label = t
        .text(BODY, cx.l.t("ui-error-state", &[]))
        .wrapping(text::Wrapping::WordOrGlyph);
    backdrop(
        t,
        stringify!(card),
        container(label)
            .class(Surface::Card)
            .padding(t.n(CARD))
            .width(Fill)
            .into(),
    )
}

fn skeleton(t: &ArcanixTheme) -> El<'static> {
    // i18n-ignore: DS dimension
    container(Space::new().width(Fill).height(t.n("size.row")))
        .class(Surface::Track)
        .into()
}

fn spacing(t: &ArcanixTheme, token: Option<&str>, absent: f32) -> f32 {
    let (key, fallback) = match token {
        Some("s") => ("space.s", 6.),  // i18n-ignore: DS spacing token
        Some("m") => ("space.m", 8.),  // i18n-ignore: DS spacing token
        Some("l") => ("space.l", 14.), // i18n-ignore: DS spacing token
        _ => return absent,
    };
    if t.file().tokens.contains_key(key) {
        t.n(key)
    } else {
        fallback
    }
}

fn bar<'a>(t: &ArcanixTheme, amount: f32, level: &'static str) -> El<'a> {
    progress_bar(0.0..=100., amount)
        .class(level)
        .girth(t.n(BAR))
        .into()
}
fn art<'a>(t: &ArcanixTheme, asset: Art, size: f32, inherit: bool) -> El<'a> {
    match asset {
        Art::Icon(icon) if inherit => glyph(icon, size),
        Art::Icon(icon) => t.icon(icon, size, t.c(SECONDARY)).into(),
        Art::Svg(handle) => asset_glyph(handle, size),
        Art::Raster(handle) => image(handle)
            .width(size)
            .height(size)
            .content_fit(iced::ContentFit::Contain)
            .into(),
    }
}

fn control_id(key: u64) -> String {
    format!("plugin-{key}") // i18n-ignore: stable widget identifier, never plugin data
}

fn detail<'a>(p: Prepared<'a>, cx: Ctx<'a>) -> Result<El<'a>> {
    let t = cx.theme;
    let secondary = |s: String| t.text(BODY, s).class(Some(t.c(SECONDARY)));
    let invalid = || p.n.site.report(DiagKind::UiAttributeType);
    let tile = art(t, p.art.ok_or_else(invalid)?, 24., false);
    let title = row![t.text(STRONG, p.title), secondary(p.secondary)]
        .width(FillPortion(11))
        .clip(true);
    // With bidi-isolated Fluent numbers, cosmic-text 0.15's WordOrGlyph
    // can treat a whole duration as a single oversized word. Keep the
    // isolates; fall back to glyph wrapping for these constrained labels.
    let time = container(
        secondary(p.time)
            .wrapping(text::Wrapping::Glyph)
            .align_x(Horizontal::Right)
            .width(TIME_WIDTH),
    )
    .width(FillPortion(10))
    .clip(true)
    .align_x(Horizontal::Right);
    let caption = t.n("font.caption.size"); // i18n-ignore: DS font size
    let content = row![
        tile,
        title,
        time,
        container(bar(t, p.amount, p.level)).width(56),
        container(
            t.text(STRONG, p.text)
                .size(caption)
                .align_x(Horizontal::Right)
                .wrapping(text::Wrapping::Glyph)
        )
        .align_right(40)
        .clip(true),
        t.icon(Icon::ChevronRight, 14., t.c(SECONDARY))
    ]
    .align_y(Center)
    .spacing(4);
    let selected =
        p.n.props
            .get(stringify!(selected))
            .and_then(Value::as_bool)
            .ok_or_else(invalid)?;
    let el = detail_press(
        t,
        control_id(p.key),
        content,
        selected,
        events::on_release(p.n),
    );
    Ok(events::control(el, p.n, p.key, cx.state, cx.ui))
}

fn build<'a>(p: Prepared<'a>, cx: Ctx<'a>, in_row: bool) -> Result<El<'a>> {
    let n = p.n;
    let t = cx.theme;
    let prop = |name: &str| n.props.get(name).and_then(Value::as_str);
    let invalid = || n.site.report(DiagKind::UiAttributeType);
    let role = match prop(stringify!(role)) {
        Some(stringify!(title)) => stringify!(title),
        Some(STRONG) => STRONG,
        Some(CAPTION) => CAPTION,
        _ => BODY,
    };
    let fill = prop(stringify!(fill));
    let wide = matches!(fill, Some(stringify!(width) | stringify!(both)));
    let tall = matches!(fill, Some(stringify!(height) | stringify!(both)));
    let gap = spacing(t, prop(stringify!(gap)), 0.);
    let pad = spacing(
        t,
        prop(stringify!(padding)),
        if n.el == stringify!(card) {
            t.n(CARD)
        } else {
            0.
        },
    );
    let align = match prop(stringify!(align)) {
        Some(stringify!(center)) => Center,
        Some(stringify!(end)) => Alignment::End,
        _ => Alignment::Start,
    };
    let wrap = |el: El<'a>| -> El<'a> {
        if pad == 0. && !wide && !tall && n.el != stringify!(card) {
            return el;
        }
        let mut c = container(el).padding(pad);
        if wide {
            c = c.width(Fill)
        }
        if tall {
            c = c.height(Fill)
        }
        if n.el == stringify!(card) {
            backdrop(t, stringify!(card), c.class(Surface::Card).into())
        } else {
            c.into()
        }
    };
    match n.el {
        stringify!(column) | stringify!(card) | stringify!(list) => {
            let body = if p.children.iter().any(|c| c.n.key.is_some()) {
                let mut out = keyed::Column::new().align_items(align).spacing(gap);
                for child in p.children {
                    let key = child.key;
                    out = out.push(key, events::keyed(build(child, cx, false)?, key))
                }
                out.into()
            } else {
                let mut out = Column::new().align_x(align).spacing(gap);
                for child in p.children {
                    out = out.push(build(child, cx, false)?)
                }
                out.into()
            };
            Ok(wrap(body))
        }
        stringify!(row) => {
            let mut out = Row::new().align_y(align).spacing(gap).clip(true);
            // In a caption / spacer / value row, reserve the trailing value
            // before measuring the caption. Otherwise iced's left-to-right
            // shrink pass can give the last label zero width.
            let mut children = p.children;
            if let Some(i) = children
                .iter()
                .position(|c| c.n.el == stringify!(spacer) && c.n.props.is_empty())
                && i > 0
                && i + 1 < children.len()
                && children.iter().enumerate().all(|(j, c)| {
                    j == i
                        || matches!(
                            c.n.el,
                            stringify!(text) | stringify!(time) | stringify!(value)
                        )
                })
            {
                let mut start = Row::new().align_y(align).spacing(gap).clip(true);
                for child in children.drain(..=i) {
                    start = start.push(build(child, cx, true)?);
                }
                out = out.push(start.width(Fill))
            }
            for child in children {
                let key = child.n.key.as_ref().map(|_| child.key);
                let child = build(child, cx, true)?;
                out = out.push(if let Some(k) = key {
                    events::keyed(child, k)
                } else {
                    child
                })
            }
            Ok(wrap(out.into()))
        }
        stringify!(scroll) => {
            let child = p.children.into_iter().next().ok_or_else(invalid)?;
            Ok(wrap(scrollable(build(child, cx, false)?).into()))
        }
        stringify!(spacer) => {
            let mut s = Space::new();
            if wide || (fill.is_none() && in_row) {
                s = s.width(Fill)
            }
            if tall || (fill.is_none() && !in_row) {
                s = s.height(Fill)
            }
            Ok(s.into())
        }
        stringify!(divider) => Ok(container(Space::new().width(Fill).height(1))
            .class(Surface::Track)
            .into()),
        stringify!(text) | stringify!(time) | stringify!(value) => {
            let mut label = t.text(role, p.text);
            if prop(stringify!(tone)) == Some(stringify!(secondary)) {
                label = label.class(Some(t.c(SECONDARY)))
            }
            if n.el == stringify!(time) {
                label = label.wrapping(text::Wrapping::Glyph)
            } else if n.el != stringify!(value) {
                label = label.wrapping(text::Wrapping::WordOrGlyph)
            }
            Ok(label.into())
        }
        stringify!(badge) => Ok(container(t.text(CAPTION, p.text).class(Some(t.c(p.level))))
            .class(Surface::Track)
            .padding([2, 6])
            .into()),
        stringify!(skeleton) => Ok(skeleton(t)),
        stringify!(icon) | stringify!(image) => Ok(art(
            t,
            p.art.ok_or_else(invalid)?,
            if n.el == stringify!(image) { 64. } else { 18. },
            false,
        )),
        stringify!(progress) => Ok(bar(t, p.amount, p.level)),
        stringify!(meter) => {
            let mut out = column![
                row![
                    t.text(STRONG, p.title),
                    Space::new().width(Fill),
                    t.text(STRONG, p.text)
                ],
                bar(t, p.amount, p.level)
            ]
            .spacing(6);
            if !p.secondary.is_empty() {
                out = out.push(t.text(CAPTION, p.secondary))
            }
            Ok(out.into())
        }
        stringify!(detail) => detail(p, cx),
        _ => input(p, cx),
    }
}

fn input<'a>(p: Prepared<'a>, cx: Ctx<'a>) -> Result<El<'a>> {
    let n = p.n;
    let t = cx.theme;
    let id = control_id(p.key);
    let invalid = || n.site.report(DiagKind::UiAttributeType);
    let edit = move |v| UiMsg::Input(n.id.clone(), v);
    let el: El<'a> = match n.el {
        stringify!(button) => {
            let variant = match n.props.get(stringify!(variant)).and_then(Value::as_str) {
                Some(stringify!(glow)) => ButtonClass::Glow,
                Some(stringify!(primary)) => ButtonClass::Primary,
                Some(stringify!(secondary)) => ButtonClass::Secondary,
                Some(stringify!(quiet)) => ButtonClass::Ghost,
                _ => return Err(invalid()),
            };
            let mut content = Row::new().spacing(6).align_y(Center);
            if let Some(icon) = p.art {
                content = content.push(art(t, icon, 16., true))
            }
            press(
                t,
                id,
                content.push(t.text(BODY, p.text)),
                variant,
                events::on_release(n),
            )
        }
        stringify!(toggle) | stringify!(checkbox) => {
            let checked = n
                .props
                .get(stringify!(value))
                .and_then(Value::as_bool)
                .ok_or_else(invalid)?;
            let msg = edit(Value::Bool(!checked));
            if n.el == stringify!(checkbox) {
                checkbox(t, &id, p.text, checked, msg)
            } else {
                row![toggle(t, &id, checked, msg), t.text(BODY, p.text)]
                    .spacing(8)
                    .align_y(Center)
                    .into()
            }
        }
        stringify!(segments) | stringify!(select) => {
            let values = n
                .props
                .get(stringify!(values))
                .and_then(Value::as_array)
                .ok_or_else(invalid)?;
            let selected = values
                .iter()
                .position(|v| Some(v) == n.props.get(stringify!(value)))
                .ok_or_else(invalid)?;
            let choose = move |i: usize| values.get(i).cloned().map_or(UiMsg::Cancel, edit);
            if n.el == stringify!(select) {
                option_rows(t, id, p.options, selected, choose)
            } else {
                segments(t, id, p.options, selected, choose)
            }
        }
        stringify!(slider) => {
            let [lo, hi, value, step] = p.slider.ok_or_else(invalid)?;
            // Map into a safe, finite DS range before any f32 arithmetic.
            let span = hi - lo;
            let position = ((value - lo) / span) as f32;
            let delta = (step / span).min(1.) as f32;
            slider(t, id, 0., 1., position, delta, move |x| {
                let v = if x >= 1. {
                    hi
                } else if x <= 0. {
                    lo
                } else {
                    let steps = (f64::from(x) * span / step).round();
                    (lo + steps * step).clamp(lo, hi)
                };
                edit(Value::from(v))
            })
        }
        stringify!(input) => {
            let numeric =
                n.props.get(stringify!(type)).and_then(Value::as_str) == Some(stringify!(number));
            text_input("", &p.text)
                .id(id)
                .font(t.font(BODY))
                .class(true)
                .on_input(move |s| {
                    if s.len() > super::limits::DATA_STRING {
                        return UiMsg::Cancel;
                    }
                    if numeric {
                        UiMsg::Numeric(n.id.clone(), s)
                    } else {
                        edit(Value::String(s))
                    }
                })
                .into()
        }
        _ => return Err(invalid()),
    };
    Ok(events::control(el, n, p.key, cx.state, cx.ui))
}
