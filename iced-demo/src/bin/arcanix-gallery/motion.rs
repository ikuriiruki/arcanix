use super::*;
impl Gallery {
    pub(super) fn motion(&self) -> El<'_> {
        let t = &self.theme;
        let mut c = iced::widget::column![].spacing(12);
        for k in ["fast", "base", "enter", "exit"] {
            c = c.push(t.text("body", format!("{k}   {} мс", t.duration(k).as_millis())))
        }
        c = c
            .push(t.text(
                "caption",
                if reduced() {
                    "Уменьшение движения включено"
                } else {
                    "Уменьшение движения выключено"
                },
            ))
            .push(press(
                t,
                "popup",
                t.text("strong", "Открыть / закрыть"),
                Primary,
                Some(Msg::Popup),
            ));
        let a = self.popup.value(Instant::now());
        if a > 0. {
            c = c.push(Space::new().height(if reduced() || self.popup.to == 0. {
                0.
            } else {
                (1. - a) * t.n("motion.shift")
            }));
            let mut pop = iced::widget::column![].spacing(10);
            for label in ["Таймер", "Погода", "Календарь"] {
                pop = pop.push(
                    t.text("body", label)
                        .class(Some(t.c("text.primary").scale_alpha(a))),
                )
            }
            c = c.push(
                container(pop)
                    .padding(16)
                    .class(Tile(t.c("surface.card").scale_alpha(a))),
            )
        }
        c.into()
    }
}
