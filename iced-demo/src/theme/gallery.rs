use super::Icon;
pub const NAV_WIDTH: f32 = 204.;
pub const PAGE_EDITOR: usize = 5;
pub const PAGE_DEBUG: usize = 6;
pub const PAGES: [(&str, Icon); 7] = [
    ("nav-foundations", Icon::Palette),
    ("nav-controls", Icon::Controls),
    ("nav-menu", Icon::Menu),
    ("nav-examples", Icon::Window),
    ("nav-motion", Icon::Play),
    ("nav-editor", Icon::Settings),
    ("nav-debug", Icon::Activity),
];

pub const SIDEBAR_WIDTH: f32 = 350.;
pub const PANEL_WIDTH: f32 = 340.;
pub const PANEL_PAD: u16 = 16;
pub const EDITOR_LEFT: f32 = 340.;
pub const EDITOR_SCROLL: f32 = EDITOR_LEFT + 14.;
pub const EDITOR_GROUPS: usize = 2;
pub const DIALOG_WIDTH: f32 = 550.;
pub const DIALOG_PAD: u16 = 26;
pub const TIME_WIDTH: f32 = 144.;
pub const LANGUAGE_COLUMNS: usize = 3;
pub fn pack_caption(name: &str) -> String {
    if name.chars().count() > 8 {
        let mut short = name.chars().take(7).collect::<String>();
        short.push('…');
        short
    } else {
        name.into()
    }
}
pub const GAP: u32 = 18;
pub const CONTENT_PAD: u16 = 10;
pub const EDITOR_GAP: u32 = 16;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{Localiser, PackSet},
        theme::{ArcanixTheme, FONTS, widget::OPTIONS_PER_ROW},
    };
    #[test]
    fn pseudo_locale_fits() {
        let t = ArcanixTheme::default();
        for &font in FONTS.iter() {
            iced::advanced::graphics::text::font_system()
                .write()
                .unwrap()
                .load_font(font.into());
        }

        let l = Localiser::new("en-XA", &[], &PackSet::builtin());
        let panel = PANEL_WIDTH - 2. * PANEL_PAD as f32;
        let dialog = DIALOG_WIDTH - 2. * DIALOG_PAD as f32;
        for scale in [1., 0.6] {
            let mut failures = vec![];
            let mut check = |id: &str, role: &str, width: f32, lines: f32| {
                let value = l.t(id, &[]);
                assert!(value.starts_with("[!!"), "{id}");
                if !fits(&t, &value, role, width * scale, lines) {
                    failures.push(id.to_owned())
                }
            };
            for (id, _) in PAGES {
                check(id, "body", NAV_WIDTH - 52., 1.)
            }
            for (ids, avail) in [
                (
                    &["dialog-cancel", "dialog-install"][..],
                    (dialog - 12.) / 2. - 28.,
                ),
                (
                    &[
                        "editor-colours",
                        "editor-fonts",
                        "editor-shapes",
                        "editor-motion",
                        "editor-menu",
                        "editor-background",
                    ][..],
                    (EDITOR_LEFT - 8.) / EDITOR_GROUPS as f32,
                ),
                // Language self-names are never translated; checked below as is.
                (&["language-system"][..], panel / LANGUAGE_COLUMNS as f32),
                (
                    &["ui-reset", "example-show-dialog", "motion-open-or-close"][..],
                    panel - 28.,
                ),
            ] {
                for id in ids {
                    check(id, "body", avail, 1.)
                }
            }
            for (id, role, lines) in [
                ("dialog-title", "title", 2.),
                ("dialog-metadata", "caption", 2.),
                ("dialog-warning", "strong", 3.),
                ("dialog-permissions", "body", 5.),
                ("dialog-virus", "strong", 2.),
                ("dialog-trust", "body", 2.),
                ("dialog-consent", "body", 2.),
            ] {
                check(id, role, dialog, lines)
            }
            for width in [1100., 1280.] {
                let center = width
                    - 2. * t.n("space.pad")
                    - NAV_WIDTH
                    - 2. * GAP as f32
                    - 2. * CONTENT_PAD as f32;
                for id in [
                    "editor-foundations",
                    "editor-controls",
                    "editor-menu",
                    "editor-examples",
                ] {
                    check(
                        id,
                        "body",
                        (center - EDITOR_SCROLL - EDITOR_GAP as f32) / OPTIONS_PER_ROW as f32,
                        1.,
                    )
                }
                for id in ["controls-day", "controls-week", "controls-month"] {
                    check(id, "body", (center - SIDEBAR_WIDTH) / 3., 1.)
                }
                for id in [
                    "editor-open",
                    "editor-create-based-on",
                    "editor-save",
                    "editor-import",
                    "editor-export",
                ] {
                    check(id, "body", center / 3. - 28., 1.)
                }
            }
            for field in t.file().fields() {
                check(field.label_id.as_deref().unwrap(), "caption", panel, 2.);
                for chunk in field.options.chunks(OPTIONS_PER_ROW) {
                    for option in chunk {
                        check(
                            option.label_id.as_deref().unwrap(),
                            "body",
                            panel / chunk.len() as f32,
                            1.,
                        )
                    }
                }
            }
            assert_eq!(failures.is_empty(), scale == 1., "{failures:?}");
        }
        let en = Localiser::new("en", &[], &PackSet::builtin());
        for id in ["language-ru", "language-en"] {
            let name = en.t(id, &[]);
            assert!(
                fits(&t, &name, "body", panel / LANGUAGE_COLUMNS as f32, 1.),
                "{name}"
            );
        }
        assert!(fits(
            &t,
            &pack_caption(&"W".repeat(64)),
            "body",
            panel / LANGUAGE_COLUMNS as f32,
            1.
        ));
        for lang in ["ru", "en", "en-XA"] {
            let loc = Localiser::new(lang, &[], &PackSet::builtin());
            for m in [45, 335, 1178, 27840] {
                let value = loc.duration(std::time::Duration::from_secs(m * 60));
                assert!(fits(&t, &value, "body", TIME_WIDTH, 2.), "{value}");
            }
        }
    }
    fn fits(t: &ArcanixTheme, s: &str, role: &str, width: f32, lines: f32) -> bool {
        use iced::advanced::text::{self, Paragraph};
        type P = <iced::Renderer as text::Renderer>::Paragraph;
        let p = P::with_text(text::Text {
            content: s,
            bounds: iced::Size::new(width, f32::INFINITY),
            size: iced::Pixels(t.n(&format!("font.{role}.size"))),
            font: t.font(role),
            line_height: Default::default(),
            align_x: Default::default(),
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: if lines == 1. {
                text::Wrapping::None
            } else {
                text::Wrapping::Word
            },
        });
        let line = text::LineHeight::default()
            .to_absolute(iced::Pixels(t.n(&format!("font.{role}.size"))));

        p.min_width() <= width && p.min_bounds().height <= lines * line.0 + 0.1
    }
}
