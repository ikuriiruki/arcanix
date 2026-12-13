use super::*;
impl Gallery {
    pub(super) fn foundations<'a>(&'a self, t: &'a ArcanixTheme) -> El<'a> {
        let mut c = iced::widget::column![t.text("title", self.tr("ui-colours"))].spacing(12);
        let colors = t.colors().collect::<Vec<_>>();
        for pair in colors.chunks(2) {
            let mut r = row![].spacing(10);
            for &(k, v) in pair {
                r = r.push(
                    row![
                        container(Space::new()).width(44).height(32).class(Tile(v)),
                        t.text("caption", k)
                    ]
                    .align_y(Center)
                    .spacing(8)
                    .width(FillPortion(1)),
                )
            }
            c = c.push(r)
        }
        for role in ["display", "title", "strong", "body", "caption"] {
            c = c.push(t.text(
                role,
                format!(
                    "{}  ·  {} / {}",
                    role,
                    t.n(&format!("font.{role}.size")),
                    t.n(&format!("font.{role}.weight"))
                ),
            ))
        }
        for size in [16., 20., 24.] {
            for icons in Icon::ALL.chunks(10) {
                let mut r = row![].spacing(14);
                for &i in icons {
                    r = r.push(t.icon(i, size, t.c("text.primary")))
                }
                c = c.push(r)
            }
        }
        c.into()
    }
    pub(super) fn controls<'a>(&'a self, t: &'a ArcanixTheme) -> El<'a> {
        let mut c = iced::widget::column![
            t.text(
                "caption",
                self.tr("controls-hover-press-or-use-tab-to-preview")
            ),
            t.text("title", self.tr("controls-buttons"))
        ]
        .spacing(14);
        for on in [true, false] {
            let mut r = row![].spacing(8);
            for (index, (k, label)) in [
                (Glow, self.tr("controls-glow")),
                (Primary, self.tr("controls-primary")),
                (Secondary, self.tr("controls-secondary")),
                (Ghost, self.tr("controls-quiet")),
            ]
            .into_iter()
            .enumerate()
            {
                r = r.push(press(
                    t,
                    format!("{index}{on}"),
                    row![glyph(Icon::Play, 15.), t.text("strong", label)]
                        .spacing(6)
                        .align_y(Center),
                    k,
                    on.then_some(Msg::Noop),
                ))
            }
            c = c.push(r)
        }
        c = c
            .push(t.text("title", self.tr("controls-selection")))
            .push(segments(
                t,
                "choose", // i18n-ignore: Internal identifier or build setting.
                vec![
                    self.tr("controls-day"),
                    self.tr("controls-week"),
                    self.tr("controls-month"),
                ],
                self.choice,
                Msg::Choose,
            ))
            .push(slider(t, "level", 0., 100., self.slide, 1., Msg::Slide))
            .push(
                row![
                    toggle(t, "toggle", self.toggle, Msg::Toggle),
                    checkbox(
                        t,
                        "check",
                        self.tr("controls-show-labels"),
                        self.check,
                        Msg::Check
                    )
                ]
                .spacing(12)
                .align_y(Center),
            )
            .push(
                container(
                    text_input(&self.tr("controls-enter-text"), &self.input)
                        .id("sample-input")
                        .on_input(Msg::Input)
                        .padding(10),
                )
                .padding(4)
                .class(InputRing(
                    self.keyboard == Some(iced::widget::Id::new("sample-input")),
                )),
            )
            .push(backdrop(
                t,
                "card",
                container(t.text("body", self.tr("controls-card")))
                    .padding(12)
                    .width(Fill)
                    .class(Card)
                    .into(),
            ));
        for i in 0..2 {
            c = c.push(press(
                t,
                format!("list{i}"),
                row![
                    t.text(
                        "body",
                        if i == 0 {
                            self.tr("controls-normal-row")
                        } else {
                            self.tr("controls-selected-row")
                        }
                    ),
                    Space::new().width(Fill),
                    t.icon(Icon::ChevronRight, 16., t.c("text.secondary"))
                ],
                Row(i == 1),
                Some(Msg::Noop),
            ))
        }
        for (k, v) in [
            ("ok", 77.),
            ("warn", 40.),
            ("critical", 10.),
            ("neutral", 100.),
        ] {
            c = c.push(self.bar(
                t,
                k,
                v,
                &self.i18n.t(
                    "examples-reset",
                    &[(
                        "time",
                        Arg::S(self.i18n.until(std::time::Duration::from_secs(25 * 60))),
                    )],
                ),
            ))
        }
        c.push(
            container(
                t.text(
                    "value",
                    self.i18n
                        .duration(std::time::Duration::from_secs(1178 * 60)),
                ),
            )
            .width(48),
        )
        .into()
    }
    pub(super) fn bar<'a>(&'a self, t: &'a ArcanixTheme, k: &str, v: f32, label: &str) -> El<'a> {
        let key = level(k);
        iced::widget::column![
            row![
                t.text("caption", label.to_owned()),
                Space::new().width(Fill),
                t.text("strong", self.i18n.number("format-percent", v as f64, 0))
            ],
            progress_bar(0.0..=100., v)
                .class(key)
                .girth(t.n("size.bar"))
        ]
        .spacing(6)
        .into()
    }
}
pub(super) fn level(k: &str) -> &'static str {
    match k {
        "ok" => "level.ok",
        "warn" => "level.warn",
        "critical" => "level.critical",
        _ => "level.neutral",
    }
}
