use super::*;
impl Gallery {
    pub(super) fn panel<'a>(&'a self, t: &'a ArcanixTheme, i: usize) -> El<'a> {
        let accent = if std::ptr::eq(t, &self.theme) {
            &self.hex[i]
        } else {
            t.value("accent").as_str().unwrap()
        };
        let mut c = iced::widget::column![t.text("title", "Оформление")].spacing(12);
        let group = |k: &'static str| {
            let options = &t.field(k).options;
            let idx = options
                .iter()
                .position(|o| t.value(k) == &o.value)
                .unwrap_or(0);
            segments(
                t,
                format!("{i}{k}"),
                options.iter().map(|o| o.label.clone()).collect(),
                idx,
                move |n| Msg::Set(k.into(), json!(options[n].value)),
            )
        };
        let range = |key: &'static str, max: f32| {
            let v = t.n(key);
            iced::widget::column![
                row![
                    t.text("body", t.field(key).label.clone()),
                    Space::new().width(Fill),
                    t.text(
                        "value",
                        if max == 3. {
                            format!("{v:.1}×")
                        } else {
                            format!("{v:.0}%")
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
            .push(t.text("caption", "Материал"))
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
            c = c.push(t.text("caption", "Фон непрозрачный"))
        }
        let mut sw = row![].spacing(12);
        for o in &t.field("accent").presets {
            let color = hex(&o.value).unwrap();
            let selected = t.c("accent") == color;
            sw = sw.push(press(
                t,
                format!("{i}{}", o.value),
                t.icon(
                    Icon::Check,
                    14.,
                    if selected { on_accent(color) } else { color },
                ),
                Swatch(color, selected),
                Some(Msg::Set("accent".into(), json!(o.value))),
            ))
        }
        c = c
            .push(range("darkening", 95.))
            .push(t.text("caption", "Акцент"))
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
                t.text("caption", "Введите цвет в формате #RRGGBB")
                    .class(Some(t.c("level.critical"))),
            )
        }
        c = c
            .push(t.text("caption", "Скругление"))
            .push(group("roundness"))
            .push(t.text("caption", "Начертание"))
            .push(group("font.weights"))
            .push(range("motion.speed", 3.))
            .push(press(
                t,
                format!("reset{i}"),
                t.text("strong", "Сбросить"),
                Secondary,
                Some(Msg::Reset),
            ));
        container(c).width(340).padding(16).class(Panel).into()
    }
}
