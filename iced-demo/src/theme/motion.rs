use super::*;
use std::time::{Duration, Instant};
#[derive(Clone, Copy, Debug)]
pub struct Curve([f32; 4]);
impl Curve {
    pub fn parse(s: &str) -> Option<Self> {
        Some(Self(match s {
            "linear" => [0., 0., 1., 1.],
            "ease" => [0.25, 0.1, 0.25, 1.],
            "ease-in" => [0.42, 0., 1., 1.],
            "ease-out" => [0., 0., 0.58, 1.],
            "ease-in-out" => [0.42, 0., 0.58, 1.],
            "emphasized" => [0.2, 0.8, 0.2, 1.],
            _ => {
                let a: [f32; 4] = s
                    .strip_prefix("cubic-bezier(")?
                    .strip_suffix(')')?
                    .split(',')
                    .map(|x| x.trim().parse::<f32>())
                    .collect::<Result<Vec<_>, _>>()
                    .ok()?
                    .try_into()
                    .ok()?;
                if !a.iter().all(|n| n.is_finite())
                    || ![a[0], a[2]].iter().all(|n| (0.0..=1.).contains(n))
                {
                    return None;
                }
                a
            }
        }))
    }
    pub fn at(self, x: f32) -> f32 {
        if x <= 0. || x >= 1. {
            return x.clamp(0., 1.);
        }
        let [a, b, c, d] = self.0;
        let bez = |t: f32, u: f32, v: f32| 3. * t * (1. - t) * ((1. - t) * u + t * v) + t * t * t;
        let (mut l, mut r) = (0., 1.);
        for _ in 0..30 {
            let t = (l + r) / 2.;
            if bez(t, a, c) < x { l = t } else { r = t }
        }
        bez((l + r) / 2., b, d)
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    pub to: f32,
    start: Instant,
    duration: Duration,
    curve: Curve,
}
impl Tween {
    pub fn settled(v: f32) -> Self {
        Self {
            from: v,
            to: v,
            start: Instant::now(),
            duration: Duration::ZERO,
            curve: Curve([0., 0., 1., 1.]),
        }
    }
    pub fn running(&self, now: Instant) -> bool {
        self.from != self.to && now.saturating_duration_since(self.start) < self.duration
    }
    pub fn value(&self, now: Instant) -> f32 {
        if !self.running(now) {
            return self.to;
        }
        self.from
            + (self.to - self.from)
                * self
                    .curve
                    .at(now.saturating_duration_since(self.start).as_secs_f32()
                        / self.duration.as_secs_f32())
    }
    /// Time until the tween settles; zero once it has.
    pub fn remaining(&self, now: Instant) -> Duration {
        if self.running(now) {
            (self.start + self.duration).saturating_duration_since(now)
        } else {
            Duration::ZERO
        }
    }
    /// Holds the current move back, holding its start value meanwhile.
    pub fn delay(&mut self, d: Duration) {
        self.start += d
    }
    pub fn target(&mut self, v: f32, now: Instant, t: &ArcanixTheme, kind: &str, opacity: bool) {
        if v == self.to {
            return;
        }
        *self = Self {
            from: self.value(now),
            to: v,
            start: now,
            duration: if reduced() && !opacity {
                Duration::ZERO
            } else {
                t.duration(kind)
            },
            curve: Curve::parse(
                t.tokens.values[&format!("motion.{kind}.curve")]
                    .as_str()
                    .unwrap(),
            )
            .unwrap(),
        }
    }
}
impl ArcanixTheme {
    pub fn duration(&self, k: &str) -> Duration {
        Duration::from_millis(
            (self.n(&format!("motion.{k}.ms")) / self.n("motion.speed").clamp(0.5, 3.)) as u64,
        )
    }
}
pub fn reduced() -> bool {
    static CACHE: OnceLock<bool> = OnceLock::new();
    *CACHE.get_or_init(|| {
        count(2);
        system()
    })
}
#[cfg(windows)]
fn system() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
    }
    let mut enabled = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to this live stack slot.
    unsafe { SystemParametersInfoW(0x1042, 0, &mut enabled, 0) != 0 && enabled == 0 }
}
#[cfg(target_os = "linux")]
fn system() -> bool {
    use std::process::{Command, Stdio};
    let desk = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let cmd: &[&str] = if desk.contains("gnome") {
        &[
            "gsettings",
            "get",
            "org.gnome.desktop.interface",
            "enable-animations",
        ]
    } else if desk.contains("kde") {
        &[
            "kreadconfig6",
            "--file",
            "kdeglobals",
            "--group",
            "KDE",
            "--key",
            "AnimationDurationFactor",
            "--default",
            "1",
        ]
    } else if desk.contains("hyprland") {
        &["hyprctl", "getoption", "animations:enabled", "-j"]
    } else {
        return true;
    };
    let read = || -> Option<bool> {
        let mut child = Command::new(cmd[0])
            .args(&cmd[1..])
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let now = Instant::now();
        while child.try_wait().ok()?.is_none() {
            if now.elapsed() >= Duration::from_secs(1) {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let out = child.wait_with_output().ok()?;
        if !out.status.success() {
            return None;
        }
        let v = std::str::from_utf8(&out.stdout).ok()?.trim();
        match cmd[0] {
            "gsettings" => Some(!v.parse::<bool>().ok()?),
            "kreadconfig6" => Some(v.parse::<f32>().ok()? == 0.),
            _ => Some(serde_json::from_str::<Value>(v).ok()?["int"].as_i64()? == 0),
        }
    };
    read().unwrap_or_else(|| {
        eprintln!("Motion setting unavailable");
        true
    })
}
#[cfg(not(any(windows, target_os = "linux")))]
fn system() -> bool {
    false
}
#[test]
fn curves() {
    assert!((Curve::parse("emphasized").unwrap().at(0.25) - 0.7673).abs() < 0.002);
    assert!(Curve::parse("cubic-bezier(2,0,1,1)").is_none())
}
