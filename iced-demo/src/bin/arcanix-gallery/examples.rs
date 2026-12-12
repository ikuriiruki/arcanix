use super::*;
impl Gallery {
    pub(super) fn examples(&self) -> El<'_> {
        let t = &self.theme;
        let mut c = iced::widget::column![
            row![
                t.text("title", "Лимиты агентов"),
                Space::new().width(Fill),
                t.text("caption", "4 мин назад"),
                t.icon(Icon::Refresh, 16., t.c("text.secondary"))
            ]
            .spacing(8)
        ]
        .spacing(10);
        for (name, time, k, v) in [
            ("Codex · Plus", "45m", "critical", 0.),
            ("Claude · Pro", "5h 35m", "critical", 10.),
            ("Antigravity", "19h 38m", "ok", 98.),
            ("Copilot · Free", "19d 8h", "neutral", 100.),
        ] {
            c = c.push(press(
                t,
                name,
                row![
                    container(t.text("strong", name[..1].to_owned()))
                        .center_x(28)
                        .center_y(28)
                        .class(Tile(t.c("surface.control"))),
                    self.bar(k, v, &format!("{name}    {time}")),
                    t.icon(Icon::ChevronRight, 16., t.c("text.secondary"))
                ]
                .align_y(Center)
                .spacing(8),
                Row(v == 10.),
                Some(Msg::Noop),
            ))
        }
        c = c.push(
            container(
                iced::widget::column![
                    t.text("strong", "Claude"),
                    self.bar("ok", 77., "5h · сброс через 25 мин"),
                    self.bar("critical", 10., "Неделя · сброс через 5ч 35м")
                ]
                .spacing(12),
            )
            .class(Card)
            .padding(t.n("space.card")),
        );
        iced::widget::column![
            container(c).class(Panel).padding(16).width(380),
            press(
                t,
                "show",
                t.text("strong", "Показать диалог"),
                Secondary,
                Some(Msg::Dialog)
            ),
            self.panel(1)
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
