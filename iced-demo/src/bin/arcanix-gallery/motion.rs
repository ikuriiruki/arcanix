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
                Glow,
                Some(Msg::Popup),
            ));
        let a = self.popup.value(self.clock);
        if a > 0. {
            // The slide lives in top padding, not in a spacer: iced's column drops
            // the spacing around a zero-height child, so a spacer shrinking to 0
            // made the card leap 12 px on the last frame. Whole physical pixels keep
            // the card and its pixel-snapped text moving together.
            let px = self.debug.scale.max(1.);
            let shift = if reduced() || self.popup.to == 0. {
                0.
            } else {
                ((1. - a) * t.n("motion.shift") * px).round() / px
            };
            let mut pop = iced::widget::column![].spacing(10);
            for label in ["Таймер", "Погода", "Календарь"] {
                pop = pop.push(
                    t.text("body", label)
                        .class(Some(t.c("text.primary").scale_alpha(a))),
                )
            }
            c = c.push(
                container(backdrop_alpha(
                    t,
                    "card",
                    container(pop).padding(16).class(Fade(a)).into(),
                    a,
                ))
                .padding(iced::Padding::ZERO.top(shift)),
            )
        }
        c.into()
    }
}
