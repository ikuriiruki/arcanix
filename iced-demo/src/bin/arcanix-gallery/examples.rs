use super::{controls::level, *};
impl Gallery {
    pub(super) fn examples<'a>(&'a self, t: &'a ArcanixTheme) -> El<'a> {
        let sub = |s: &'static str| t.text("body", s).class(Some(t.c("text.secondary")));
        let tile = |bg: &str, fg: &str, s: &'static str| {
            container(t.text("strong", s).class(Some(t.c(fg))))
                .center_x(24)
                .center_y(24)
                .class(Tile(t.c(bg)))
        };
        let mut c = iced::widget::column![
            row![
                container(Space::new())
                    .width(20)
                    .height(20)
                    .class(Tile(t.c("accent"))),
                t.text("title", "Arcanix"),
                sub("· Лимиты агентов"),
                Space::new().width(Fill),
                sub("4 мин назад"),
                t.icon(Icon::Refresh, 14., t.c("text.secondary"))
            ]
            .align_y(Center)
            .spacing(8)
        ]
        .spacing(6);
        for (logo, name, plan, time, k, v) in [
            (
                tile("example.logo0.bg", "example.logo0.fg", "C"),
                "Codex",
                " · Plus",
                "45m",
                "neutral",
                0.,
            ),
            (
                tile("example.logo1.bg", "example.logo1.fg", "✳"),
                "Claude",
                " · Pro",
                "5h 35m",
                "critical",
                10.,
            ),
            (
                tile("example.logo2.bg", "example.logo2.fg", "A"),
                "Antigravity",
                "",
                "19h 38m",
                "ok",
                98.,
            ),
            (
                tile("example.logo3.bg", "example.logo3.fg", "⌘"),
                "Copilot",
                " · Free",
                "19d 8h",
                "neutral",
                100.,
            ),
        ] {
            c = c.push(press(
                t,
                name,
                row![
                    logo,
                    row![t.text("strong", name), sub(plan)].width(Fill),
                    // Long times wrap onto two lines, as in the reference.
                    t.text("body", time)
                        .class(Some(t.c("text.secondary")))
                        .wrapping(iced::widget::text::Wrapping::Word)
                        .align_x(iced::alignment::Horizontal::Right)
                        .width(56),
                    container(
                        progress_bar(0.0..=100., v)
                            .class(level(k))
                            .girth(t.n("size.bar"))
                    )
                    .width(56),
                    container(t.text("strong", format!("{v}%"))).align_right(40),
                    t.icon(Icon::ChevronRight, 14., t.c("text.secondary"))
                ]
                .align_y(Center)
                .spacing(8),
                Row(v == 10.),
                Some(Msg::Noop),
            ))
        }
        let limit = |head: &'static str, tail: &'static str, k: &'static str, v: f32| {
            iced::widget::column![
                row![
                    t.text("strong", head),
                    sub(tail),
                    Space::new().width(Fill),
                    t.text("strong", format!("{v}%"))
                ],
                progress_bar(0.0..=100., v)
                    .class(level(k))
                    .girth(t.n("size.bar"))
            ]
            .spacing(8)
        };
        let material = &t.field("material").options;
        let picked = material
            .iter()
            .position(|o| t.value("material") == &o.value)
            .unwrap_or(0);
        let dim = t.n("darkening");
        c = c
            .push(backdrop(
                t,
                "card",
                container(
                    iced::widget::column![
                        row![
                            t.text("title", "Claude"),
                            Space::new().width(Fill),
                            sub("Остаток ⇅")
                        ],
                        limit("5h", " · сброс через 25 мин", "ok", 77.),
                        limit("Неделя", " · сброс через 5ч 35м", "critical", 10.)
                    ]
                    .spacing(14),
                )
                .class(Card)
                .padding(t.n("space.card"))
                .into(),
            ))
            .push(Space::new().height(6))
            .push(sub("Материал окна"))
            .push(segments(
                t,
                "ex-material",
                material.iter().map(|o| o.label.clone()).collect(),
                picked,
                move |n| Msg::Set("material".into(), json!(material[n].value)),
            ))
            .push(
                row![
                    t.text("body", "Затемнение"),
                    container(slider(t, "ex-dim", 0., 95., dim, 1., |x| {
                        Msg::Set("darkening".into(), json!(x))
                    }))
                    .width(Fill),
                    t.text("strong", format!("{dim:.0}%"))
                        .class(Some(t.c("accent")))
                ]
                .align_y(Center)
                .spacing(14),
            )
            .push(
                row![
                    Space::new().width(Fill),
                    press(
                        t,
                        "ex-reset",
                        t.text("strong", "Сбросить"),
                        Secondary,
                        Some(Msg::Reset)
                    ),
                    press(
                        t,
                        "ex-apply",
                        t.text("strong", "Применить"),
                        Glow,
                        Some(Msg::Noop)
                    )
                ]
                .spacing(10),
            );
        // The backdrop the original screenshot sits on: navy with blue, amber and
        // violet washing in from the edges.
        // Nested so each layer takes the card's size; a stack inside the scrolling
        // page would size itself from a Fill layer and collapse.
        let stage = container(container(c).class(Panel).padding(16).width(380)).padding(28);
        let stage = backdrop(t, "example", stage.into());
        iced::widget::column![
            stage,
            press(
                t,
                "show",
                t.text("strong", "Показать диалог"),
                Secondary,
                Some(Msg::Dialog)
            ),
            self.panel(t, 1)
        ]
        .spacing(20)
        .into()
    }
    pub(super) fn dialog_view(&self, agreed: bool) -> El<'_> {
        let t = self.theme.dialog_theme();
        let danger = t.c("level.critical");
        let card = iced::widget::column![
            t.icon(Icon::Warning,32.,danger),
            t.text("title","Плагин получит доступ к вашему компьютеру").class(Some(danger)),
            t.text("caption","Пример · 1.0 · Процесс · Автор не подтверждён · Без проверки"),
            t.text("strong","Мы не можем контролировать, что плагин будет делать на вашем компьютере.").wrapping(iced::widget::text::Wrapping::Word),
            t.text("body","Он работает с правами вашей учётной записи и может без дополнительного подтверждения читать, изменять и удалять доступные вам файлы, отправлять данные через интернет, скачивать файлы и запускать программы.").wrapping(iced::widget::text::Wrapping::Word),
            t.text("strong","В плагине может быть вирус."),
            t.text("body","Устанавливайте его, только если доверяете автору."),
            checkbox(&t,"agree","Я понимаю риск и хочу продолжить",agreed,Msg::Agree),
            row![press(&t,"cancel",t.text("strong","Отмена"),Secondary,Some(Msg::Cancel)),
            press(&t,"confirm",t.text("strong","Установить на свой риск"),Primary,agreed.then_some(Msg::Confirm))].spacing(12)].spacing(16);
        container(
            container(card)
                .width(550)
                .padding(26)
                .class(Surface::Dialog),
        )
        .center(Fill)
        .class(Scrim)
        .into()
    }
}
