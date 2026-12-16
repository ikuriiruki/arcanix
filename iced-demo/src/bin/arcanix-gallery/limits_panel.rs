//! Live gallery reference. This has no plugin runtime or fixture dependencies.
use iced::{
    Center, Element,
    Length::{Fill, FillPortion},
    alignment::Horizontal,
    widget::{Space, column, container, progress_bar, row, text},
};
use orbit_settings::{
    i18n::{Arg, Localiser},
    theme::{
        ArcanixTheme, Icon,
        Surface::{Card, Panel, Tile},
        gallery::TIME_WIDTH,
        widget::{backdrop, detail_press, segments},
    },
};
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
struct Limit {
    minutes: u64,
    remaining: u8,
    class: &'static str,
}

const fn limit(minutes: u64, remaining: u8, class: &'static str) -> Limit {
    Limit {
        minutes,
        remaining,
        class,
    }
}

#[derive(Debug)]
pub struct Account {
    name: &'static str,
    plan: &'static str,
    logo: (&'static str, &'static str, &'static str),
    summary: Limit,
    session: Limit,
    week: Limit,
}

// The gallery owns its data, including its original theme-driven logo tiles.
static ACCOUNTS: [Account; 4] = [
    Account {
        name: "Codex",
        plan: " · Plus",
        logo: ("example.logo0.bg", "example.logo0.fg", "C"),
        summary: limit(45, 0, "level.neutral"),
        session: limit(45, 0, "level.neutral"),
        week: limit(2880, 63, "level.ok"),
    },
    Account {
        name: "Claude",
        plan: " · Pro",
        logo: ("example.logo1.bg", "example.logo1.fg", "✳"),
        summary: limit(335, 10, "level.critical"),
        session: limit(25, 77, "level.ok"),
        week: limit(335, 10, "level.critical"),
    },
    Account {
        name: "Antigravity",
        plan: "",
        logo: ("example.logo2.bg", "example.logo2.fg", "A"),
        summary: limit(1178, 98, "level.ok"),
        session: limit(140, 85, "level.ok"),
        week: limit(1178, 98, "level.ok"),
    },
    Account {
        name: "Copilot",
        plan: " · Free",
        logo: ("example.logo3.bg", "example.logo3.fg", "⌘"),
        summary: limit(27840, 100, "level.neutral"),
        session: limit(240, 100, "level.neutral"),
        week: limit(1980, 100, "level.neutral"),
    },
];

#[derive(Debug, Clone, Copy)]
pub enum Action {
    Select(&'static Account),
    Sort(usize),
}

pub struct State {
    selected: &'static Account,
    by_used: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            selected: &ACCOUNTS[1],
            by_used: false,
        }
    }
}

impl State {
    pub fn update(&mut self, action: Action) {
        match action {
            Action::Select(account) => self.selected = account,
            Action::Sort(index) => self.by_used = index == 1,
        }
    }
}

/// Entire comparison area, excluding the demo header, scene and settings.
pub fn panel(
    t: &ArcanixTheme,
    l: &Localiser,
    state: &State,
) -> Element<'static, Action, ArcanixTheme> {
    let sub = |s: &str| {
        t.text("body", s.to_owned())
            .class(Some(t.c("text.secondary")))
    };
    let percent = |v: u8| t.text("strong", l.number("format-percent", v as f64, 0));
    let bar = |v: Limit| {
        progress_bar(0.0..=100., v.remaining as f32)
            .class(v.class)
            .girth(t.n("size.bar"))
    };
    let mut accounts = ACCOUNTS.each_ref();
    accounts.sort_by_key(|a| {
        let v = a.summary.remaining;
        if state.by_used { 100 - v } else { v }
    });
    let mut list = column![].spacing(6);
    for a in accounts {
        let (bg, fg, mark) = a.logo;
        let tile = container(t.text("strong", mark).class(Some(t.c(fg))))
            .center_x(24)
            .center_y(24)
            .class(Tile(t.c(bg)));
        let time = l.duration(Duration::from_secs(a.summary.minutes * 60));
        // At 380 px the two text columns have 182 px between them. Cap
        // the time at TIME_WIDTH, but allow it to shrink and wrap as needed.
        let detail = row![
            tile,
            row![t.text("strong", a.name), sub(a.plan)].width(FillPortion(11)),
            container(
                sub(&time)
                    .wrapping(text::Wrapping::Word)
                    .align_x(Horizontal::Right)
                    .width(TIME_WIDTH)
            )
            .width(FillPortion(10))
            .align_x(Horizontal::Right),
            container(bar(a.summary)).width(56),
            // Some platform fallback fonts make a full-size "100%" wider than 40 px.
            container(percent(a.summary.remaining).size(t.n("font.caption.size"))).align_right(40),
            t.icon(Icon::ChevronRight, 14., t.c("text.secondary")),
        ]
        .align_y(Center)
        .spacing(4);
        list = list.push(detail_press(
            t,
            a.name,
            detail,
            state.selected.name == a.name,
            Some(Action::Select(a)),
        ));
    }

    let scale = |heading: String, v: Limit| {
        let time = l.until(Duration::from_secs(v.minutes * 60));
        column![
            row![
                t.text("strong", heading),
                sub(" · "),
                sub(&l.t("examples-reset", &[("time", Arg::S(time))])),
                Space::new().width(Fill),
                percent(v.remaining),
            ],
            bar(v),
        ]
        .spacing(8)
    };
    let card = column![
        row![
            t.text("title", state.selected.name),
            Space::new().width(Fill),
            sub(&l.t("examples-remaining", &[])),
        ],
        scale(
            l.duration(Duration::from_secs(5 * 3600)),
            state.selected.session
        ),
        scale(l.t("examples-week", &[]), state.selected.week),
    ]
    .spacing(14);
    let card = backdrop(
        t,
        "card",
        container(card)
            .class(Card)
            .padding(t.n("space.card"))
            .into(),
    );
    let sort = segments(
        t,
        "ex-sort",
        vec![
            l.t("examples-sort-remaining", &[]),
            l.t("examples-sort-used", &[]),
        ],
        usize::from(state.by_used),
        Action::Sort,
    );
    container(column![list, card, sort].spacing(6))
        .class(Panel)
        .padding(16)
        .width(380)
        .into()
}
