use super::*;
use iced::{
    Event, Length, Rectangle, Renderer, Size,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        widget::{Tree, tree},
    },
    widget::column,
};
use std::{collections::VecDeque, time::Duration};

#[derive(Default)]
pub struct Stats {
    pub info: Option<iced::system::Information>,
    pub scale: f32,
    pub size: iced::Size,
    pub meter: Reading,
    /// Forces a redraw every frame to measure the ceiling.
    pub stress: bool,
}
/// Once-a-second summary published by [`meter`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Reading {
    fps: usize,
    mean: f32,
    worst: f32,
    /// (private working set, working set) in bytes; Task Manager shows the first.
    memory: Option<(u64, u64)>,
}
#[derive(Default)]
struct Frames(VecDeque<Instant>);
impl Frames {
    /// Keeps one second of frame timestamps.
    fn frame(&mut self, now: Instant) {
        self.0.push_back(now);
        while self
            .0
            .front()
            .is_some_and(|t| now.duration_since(*t) > Duration::from_secs(1))
        {
            self.0.pop_front();
        }
    }
    /// (frames in the last second, mean and worst gap between them in ms)
    fn rate(&self) -> (usize, f32, f32) {
        let gaps: Vec<f32> = self
            .0
            .iter()
            .zip(self.0.iter().skip(1))
            .map(|(a, b)| b.duration_since(*a).as_secs_f32() * 1000.)
            .collect();
        let mean = gaps.iter().fold(0., |a, b| a + b) / gaps.len().max(1) as f32; // sum() of nothing is -0.0
        (self.0.len(), mean, gaps.iter().copied().fold(0., f32::max))
    }
}
/// Invisible widget that counts the frames the window really draws, without
/// asking for any itself, and reports once a second. The report is one message,
/// so an idle window costs one redraw per second instead of a redraw
/// every frame.
struct Meter;
#[derive(Default)]
struct MeterState {
    frames: Frames,
    last: Option<Instant>,
}
impl Widget<Msg, ArcanixTheme, Renderer> for Meter {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<MeterState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(MeterState::default())
    }
    fn size(&self) -> Size<Length> {
        // Not Fixed(0): iced's Column and Stack silently drop children of that
        // size, so the meter would never see an event. Layout still takes no room.
        Size::new(Length::Shrink, Length::Shrink)
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }
    fn update(
        &mut self,
        t: &mut Tree,
        e: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        sh: &mut Shell<'_, Msg>,
        _: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = e else {
            return;
        };
        let s = t.state.downcast_mut::<MeterState>();
        s.frames.frame(*now);
        let last = *s.last.get_or_insert(*now);
        if now.duration_since(last) >= Duration::from_secs(1) {
            s.last = Some(*now);
            let (fps, mean, worst) = s.frames.rate();
            sh.publish(Msg::Meter(Reading {
                fps,
                mean,
                worst,
                memory: memory(),
            }));
        }
        sh.request_redraw_at(s.last.unwrap_or(*now) + Duration::from_secs(1));
    }
    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &ArcanixTheme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }
}
#[cfg(windows)]
fn memory() -> Option<(u64, u64)> {
    /// PROCESS_MEMORY_COUNTERS_EX2: cb, page faults, then SIZE_T fields up to
    /// PrivateWorkingSetSize (index 9), then SharedCommitUsage.
    #[repr(C)]
    struct Counters {
        cb: u32,
        faults: u32,
        sizes: [usize; 10],
        shared: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters {
        cb: size_of::<Counters>() as u32,
        faults: 0,
        sizes: [0; 10],
        shared: 0,
    };
    // SAFETY: -1 is the current-process pseudo handle; the struct is sized by cb.
    let ok = unsafe { K32GetProcessMemoryInfo(-1, &mut c, c.cb) } != 0;
    ok.then_some((c.sizes[9] as u64, c.sizes[1] as u64))
}
#[cfg(not(windows))]
fn memory() -> Option<(u64, u64)> {
    None
}
impl Gallery {
    pub(super) fn debug(&self) -> El<'_> {
        let t = &self.theme;
        let d = &self.debug;
        let m = d.meter;
        let info = d.info.as_ref();
        let get = |f: fn(&iced::system::Information) -> String| info.map_or("…".into(), f);
        let yes = |b: bool| {
            if b {
                self.tr("debug-yes")
            } else {
                self.tr("debug-no")
            }
        };
        let mb = |b: u64| self.i18n.number("debug-mb", b as f64 / 1_048_576., 1);
        let card = |title: String, rows: Vec<(String, String)>| {
            let mut c = column![t.text("title", title)].spacing(8);
            for (k, v) in rows {
                c = c.push(row![t.text("body", k).width(220), t.text("value", v)].spacing(12));
            }
            backdrop(
                t,
                "card",
                container(c).padding(16).width(Fill).class(Card).into(),
            )
        };
        column![
            iced::Element::new(Meter),
            t.text("caption", self.tr("debug-description")),
            row![
                toggle(t, "stress", d.stress, Msg::Stress),
                t.text("body", self.tr("debug-stress-test-redraw-every-frame"))
            ]
            .spacing(12)
            .align_y(Center),
            card(
                self.tr("debug-rendering"),
                vec![
                    (
                        self.tr("debug-renderer-build"),
                        if cfg!(feature = "gpu") {
                            "GPU · wgpu"
                        } else {
                            "CPU · tiny-skia"
                        }
                        .into()
                    ),
                    (
                        self.tr("debug-graphics-api"),
                        get(|i| i.graphics_backend.clone())
                    ),
                    (self.tr("debug-gpu"), get(|i| i.graphics_adapter.clone())),
                    (self.tr("debug-frames-per-second"), m.fps.to_string()),
                    (
                        self.tr("debug-frame-interval"),
                        self.i18n.t(
                            "debug-gaps",
                            &[
                                ("mean", Arg::S(self.i18n.n(m.mean as f64, 1))),
                                ("worst", Arg::S(self.i18n.n(m.worst as f64, 1)))
                            ]
                        )
                    ),
                    (
                        "WGPU_BACKEND".into(),
                        std::env::var("WGPU_BACKEND").unwrap_or("—".into())
                    ),
                ]
            ),
            card(
                self.tr("debug-window"),
                vec![
                    (
                        self.tr("debug-size"),
                        format!("{:.0} × {:.0}", d.size.width, d.size.height)
                    ),
                    (self.tr("debug-scale"), self.i18n.n(d.scale as f64, 2)),
                    (self.tr("debug-dwm-glass"), yes(t.glass())),
                    (
                        self.tr("debug-material"),
                        t.value("material").as_str().unwrap_or("").into()
                    ),
                ]
            ),
            card(
                self.tr("debug-theme"),
                vec![
                    (
                        self.tr("debug-revision"),
                        iced::theme::Base::name(t).to_string()
                    ),
                    (
                        self.tr("debug-font-weight"),
                        t.value("font.weights").as_str().unwrap_or("").into()
                    ),
                    (
                        self.tr("debug-animation-speed"),
                        self.i18n
                            .number("format-factor", t.n("motion.speed") as f64, 1)
                    ),
                    (self.tr("debug-reduced-motion"), yes(reduced())),
                ]
            ),
            card(
                self.tr("debug-system"),
                vec![
                    (
                        self.tr("debug-os"),
                        get(|i| format!(
                            "{} {}",
                            i.system_name.clone().unwrap_or_default(),
                            i.system_version.clone().unwrap_or_default()
                        ))
                    ),
                    (
                        self.tr("debug-cpu"),
                        info.map_or("…".into(), |i| {
                            let n = i.cpu_cores.unwrap_or(0) as f64;
                            self.i18n.t(
                                "debug-cores",
                                &[
                                    ("cpu", Arg::S(i.cpu_brand.clone())),
                                    ("n", Arg::N(n)),
                                    ("display", Arg::S(self.i18n.n(n, 0))),
                                ],
                            )
                        })
                    ),
                    (
                        self.tr("debug-memory-task-manager"),
                        m.memory.map_or("…".into(), |(p, _)| mb(p))
                    ),
                    (
                        self.tr("debug-working-set"),
                        m.memory.map_or("…".into(), |(_, w)| mb(w))
                    ),
                    (
                        self.tr("debug-build"),
                        if cfg!(debug_assertions) {
                            "debug" // i18n-ignore: Internal identifier or build setting.
                        } else {
                            "release" // i18n-ignore: Internal identifier or build setting.
                        }
                        .into()
                    ),
                ]
            ),
        ]
        .spacing(14)
        .into()
    }
}
#[test]
fn frame_rate_window() {
    let mut s = Frames::default();
    let t0 = Instant::now();
    for i in 0..=120 {
        s.frame(t0 + Duration::from_millis(i * 10))
    }
    let (n, mean, worst) = s.rate();
    assert_eq!(n, 101);
    assert!((mean - 10.).abs() < 0.01 && (worst - 10.).abs() < 0.01);
}
#[cfg(windows)]
#[test]
fn reads_own_memory() {
    let (private, working) = memory().unwrap();
    assert!(private > 0 && working >= private);
}
#[test]
fn meter_survives_column_push() {
    // iced drops children with a Fixed(0) side; the meter must not be one.
    assert!(!Meter.size().is_void());
}
