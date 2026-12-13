use super::*;
impl Gallery {
    pub(super) fn panel<'a>(&'a self, t: &'a ArcanixTheme, i: usize) -> El<'a> {
        let labels = self.i18n.with_theme(&t.assets);
        let accent = if std::ptr::eq(t, &self.theme) {
            &self.hex[i]
        } else {
            t.value("accent").as_str().unwrap()
        };
        let mut c = iced::widget::column![t.text("title", self.tr("ui-appearance"))].spacing(12);
        let mut choices = vec![("system".to_string(), self.tr("language-system"))];
        choices.extend(self.i18n.choices.iter().map(|(tag, n)| {
            (
                tag.clone(),
                n.clone()
                    .unwrap_or_else(|| self.tr(&format!("language-{tag}"))),
            )
        }));
        for (irow, chunk) in choices.chunks(LANGUAGE_COLUMNS).enumerate() {
            let tags = chunk.to_vec();
            let full = tags
                .iter()
                .map(|(_, n)| n.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            let buttons = segments(
                t,
                format!("lang{i}-{irow}"),
                tags.iter()
                    .map(|(tag, n)| {
                        if matches!(tag.as_str(), "ru" | "en" | "system") {
                            n.clone()
                        } else {
                            pack_caption(n)
                        }
                    })
                    .collect(),
                tags.iter()
                    .position(|(tag, _)| *tag == self.language)
                    .unwrap_or(tags.len()),
                move |n| Msg::Language(tags[n].0.clone()),
            );
            c = c.push(iced::widget::tooltip(
                buttons,
                t.text("caption", full),
                iced::widget::tooltip::Position::Top,
            ));
        }
        for d in self
            .warning
            .iter()
            .chain(&self.i18n.runtime_warnings())
            .chain(&self.i18n.warnings)
            .chain(&t.assets.translation_warnings)
            .take(4)
        {
            c = c.push(t.text("caption", self.i18n.diag(d)))
        }
        let group = |k: &'static str| {
            let options = &t.field(k).options;
            let idx = options
                .iter()
                .position(|o| t.value(k) == &o.value)
                .unwrap_or(0);
            option_rows(
                t,
                format!("{i}{k}"),
                options
                    .iter()
                    .map(|o| labels.label(o.label_id.as_deref(), &o.label))
                    .collect(),
                idx,
                move |n| Msg::Set(k.into(), json!(options[n].value)),
            )
        };
        let range = |key: &'static str, max: f32| {
            let v = t.n(key);
            iced::widget::column![
                row![
                    t.text(
                        "body",
                        labels.label(t.field(key).label_id.as_deref(), &t.field(key).label)
                    ),
                    Space::new().width(Fill),
                    t.text(
                        "value",
                        if max == 3. {
                            self.i18n.number("format-factor", v as f64, 1)
                        } else {
                            self.i18n.number("format-percent", v as f64, 0)
                        }
                    )
                ],
                slider(
                    t,
                    format!("{i}{key}"),
                    if max == 3. { 0.5 } else { 0. },
                    max,
                    v,
                    if max == 3. { 0.1 } else { 1. },
                    move |x| Msg::Set(key.into(), json!(x))
                )
            ]
        };
        c = c
            .push(t.text("caption", self.tr("ui-material")))
            .push(group("material"));
        if t.glass() {
            c = c.push(range(
                if t.value("material") == "mica" {
                    "visibility.mica"
                } else {
                    "visibility.acrylic"
                },
                100.,
            ))
        } else {
            c = c.push(t.text("caption", self.tr("ui-opaque")))
        }
        let mut sw = row![].spacing(12);
        for o in &t.field("accent").presets {
            let color = hex(&o.value).unwrap();
            let selected = t.c("accent") == color;
            sw = sw.push(iced::widget::tooltip(
                press(
                    t,
                    format!("{i}{}", o.value),
                    t.icon(
                        Icon::Check,
                        14.,
                        if selected { on_accent(color) } else { color },
                    ),
                    Swatch(color, selected),
                    Some(Msg::Set("accent".into(), json!(o.value))),
                ),
                t.text("caption", labels.label(o.label_id.as_deref(), &o.label)),
                iced::widget::tooltip::Position::Top,
            ))
        }
        c = c
            .push(range("darkening", 95.))
            .push(t.text("caption", self.tr("ui-accent")))
            .push(sw)
            .push(
                container(
                    text_input("#RRGGBB", accent)
                        .id(format!("hex{i}"))
                        .on_input(move |s| Msg::Hex(i, s))
                        .on_submit(Msg::Submit(i))
                        .padding(10),
                )
                .padding(4)
                .class(InputRing(
                    self.keyboard == Some(iced::widget::Id::from(format!("hex{i}"))),
                )),
            );
        if accent.len() != 7 || hex(accent).is_none() {
            c = c.push(
                t.text("caption", self.tr("ui-enter"))
                    .class(Some(t.c("level.critical"))),
            )
        }
        c = c
            .push(t.text("caption", self.tr("ui-corners")))
            .push(group("roundness"))
            .push(t.text("caption", self.tr("ui-font")))
            .push(group("font.weights"))
            .push(range("motion.speed", 3.))
            .push(press(
                t,
                format!("reset{i}"),
                t.text("strong", self.tr("ui-reset")),
                Secondary,
                Some(Msg::Reset),
            ));
        container(c)
            .width(PANEL_WIDTH)
            .padding(PANEL_PAD)
            .class(Panel)
            .into()
    }
}
