use super::*;
impl Gallery {
    pub(super) fn examples<'a>(&'a self, t: &'a ArcanixTheme) -> El<'a> {
        let sub = |s: &str| {
            t.text("body", s.to_owned())
                .class(Some(t.c("text.secondary")))
        };
        let header = row![
            container(Space::new())
                .width(20)
                .height(20)
                .class(Tile(t.c("accent"))),
            t.text("title", "Arcanix"),
            sub("·"),
            sub(&self.tr("examples-header")),
            Space::new().width(Fill),
            sub(&self.i18n.ago(std::time::Duration::from_secs(240))),
            t.icon(Icon::Refresh, 14., t.c("text.secondary"))
        ]
        .align_y(Center)
        .spacing(8);
        let panel = limits_panel::panel(t, &self.i18n, &self.limits).map(Msg::Limits);
        let labels = self.i18n.with_theme(&t.assets);
        let material = &t.field("material").options;
        let picked = material
            .iter()
            .position(|o| t.value("material") == &o.value)
            .unwrap_or(0);
        let dim = t.n("darkening");
        let settings = iced::widget::column![]
            .spacing(6)
            .push(sub(&self.tr("example-window-material")))
            .push(segments(
                t,
                "ex-material",
                material
                    .iter()
                    .map(|o| labels.label(o.label_id.as_deref(), &o.label))
                    .collect(),
                picked,
                move |n| Msg::Set("material".into(), json!(material[n].value)),
            ))
            .push(
                row![
                    t.text("body", self.tr("example-dimming")),
                    container(slider(t, "ex-dim", 0., 95., dim, 1., |x| {
                        Msg::Set("darkening".into(), json!(x))
                    }))
                    .width(Fill),
                    t.text("strong", self.i18n.number("format-percent", dim as f64, 0))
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
                        t.text("strong", self.tr("example-reset")),
                        Secondary,
                        Some(Msg::Reset)
                    ),
                    press(
                        t,
                        "ex-apply",
                        t.text("strong", self.tr("example-apply")),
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
        let content = iced::widget::column![
            container(header).padding([0, 16]).width(380),
            panel,
            container(settings).class(Panel).padding(16).width(380),
        ]
        .spacing(14);
        let stage = container(content).padding(28);
        let stage = backdrop(t, "example", stage.into());
        iced::widget::column![
            stage,
            press(
                t,
                "show", // i18n-ignore: Internal identifier or build setting.
                t.text("strong", self.tr("example-show-dialog")),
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
            t.icon(Icon::Warning, 32., danger),
            t.text("title", self.tr("dialog-title")).class(Some(danger)),
            t.text("caption", self.tr("dialog-metadata")),
            t.text("strong", self.tr("dialog-warning"))
                .wrapping(iced::widget::text::Wrapping::Word),
            t.text("body", self.tr("dialog-permissions"))
                .wrapping(iced::widget::text::Wrapping::Word),
            t.text("strong", self.tr("dialog-virus")),
            t.text("body", self.tr("dialog-trust")),
            checkbox(&t, "agree", self.tr("dialog-consent"), agreed, Msg::Agree), // i18n-ignore: Internal identifier or build setting.
            row![
                press(
                    &t,
                    "cancel", // i18n-ignore: Internal identifier or build setting.
                    t.text("strong", self.tr("dialog-cancel")),
                    Secondary,
                    Some(Msg::Cancel)
                ),
                press(
                    &t,
                    "confirm", // i18n-ignore: Internal identifier or build setting.
                    t.text("strong", self.tr("dialog-install")),
                    Primary,
                    agreed.then_some(Msg::Confirm)
                )
            ]
            .spacing(12)
        ]
        .spacing(16);
        container(
            container(card)
                .width(DIALOG_WIDTH)
                .padding(DIALOG_PAD)
                .class(Surface::Dialog),
        )
        .center(Fill)
        .class(Scrim)
        .into()
    }
}
