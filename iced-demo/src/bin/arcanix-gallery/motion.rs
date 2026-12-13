use super::*;
impl Gallery {
    pub(super) fn motion(&self) -> El<'_> {
        let t = &self.theme;
        let mut c = iced::widget::column![].spacing(12);
        // i18n-ignore: Animation timing keys.
        for k in ["fast", "base", "enter", "exit"] {
            c = c.push(t.text(
                "body",
                self.i18n.t(
                    "motion-ms",
                    &[
                        ("key", Arg::S(k.to_string())),
                        (
                            "value",
                            Arg::S(self.i18n.n(t.duration(k).as_millis() as f64, 0)),
                        ),
                    ],
                ),
            ))
        }
        c = c
            .push(t.text(
                "caption",
                if reduced() {
                    self.tr("motion-reduced-motion-on")
                } else {
                    self.tr("motion-reduced-motion-off")
                },
            ))
            .push(press(
                t,
                "popup",
                t.text("strong", self.tr("motion-open-or-close")),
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
            for label in [
                self.tr("motion-timer"),
                self.tr("motion-weather"),
                self.tr("motion-calendar"),
            ] {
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
