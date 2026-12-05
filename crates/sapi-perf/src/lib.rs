//! Frame-time statistics and resolution-scale control for performance mods.
//!
//! Everything here is plain arithmetic over numbers a mod already has: how long a frame took, how
//! long the CPU spent on it and, where the game reports it, how long the GPU did. Nothing calls
//! the game, nothing allocates, and nothing takes a lock, so it is as cheap on a phone as on a
//! desktop. The game wiring (reading the numbers, applying the scale) lives in the adapters.
//!
//! The central fact it encodes: a frame costs about `max(cpu, gpu)` when the two overlap. Lowering
//! the resolution only shrinks the GPU part, in proportion to the pixel count (the square of the
//! scale). Once the CPU part is the longer one, no resolution setting makes the game faster, and
//! [`Governor`] stops lowering it instead of spending picture quality for nothing.

/// How long one frame took, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameSample {
    /// The whole frame, wall to wall, including any wait for the display.
    pub frame_ms: f32,
    /// The CPU's share: game logic and recording the frame's draw commands.
    pub cpu_ms: f32,
    /// The GPU's share, when the game measured it.
    pub gpu_ms: Option<f32>,
}

/// The last `N` frames, kept in place with no allocation.
#[derive(Clone, Debug)]
pub struct FrameWindow<const N: usize> {
    samples: [FrameSample; N],
    len: usize,
    next: usize,
}

impl<const N: usize> Default for FrameWindow<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> FrameWindow<N> {
    /// An empty window.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            samples: [FrameSample {
                frame_ms: 0.0,
                cpu_ms: 0.0,
                gpu_ms: None,
            }; N],
            len: 0,
            next: 0,
        }
    }

    /// Adds a frame, dropping the oldest once the window is full.
    pub fn push(&mut self, sample: FrameSample) {
        if N == 0 {
            return;
        }
        self.samples[self.next] = sample;
        self.next = (self.next + 1) % N;
        self.len = (self.len + 1).min(N);
    }

    /// How many frames the window holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether no frame has been added.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Forgets every frame, as when the scale changes and old samples no longer describe the game.
    pub fn clear(&mut self) {
        self.len = 0;
        self.next = 0;
    }

    fn held(&self) -> &[FrameSample] {
        &self.samples[..self.len]
    }

    /// The mean frame time, or `None` for an empty window.
    #[must_use]
    pub fn average_frame_ms(&self) -> Option<f32> {
        mean(self.held().iter().map(|s| s.frame_ms))
    }

    /// The mean CPU time, or `None` for an empty window.
    #[must_use]
    pub fn average_cpu_ms(&self) -> Option<f32> {
        mean(self.held().iter().map(|s| s.cpu_ms))
    }

    /// The mean GPU time over the frames that reported one, or `None` when none did.
    #[must_use]
    pub fn average_gpu_ms(&self) -> Option<f32> {
        mean(self.held().iter().filter_map(|s| s.gpu_ms))
    }

    /// The frame time that `fraction` (0 to 1) of the held frames were at or under, such as 0.95
    /// for the 95th percentile, or `None` for an empty window.
    #[must_use]
    pub fn percentile_frame_ms(&self, fraction: f32) -> Option<f32> {
        if self.len == 0 {
            return None;
        }
        let mut times = [0.0_f32; N];
        for (slot, sample) in times.iter_mut().zip(self.held()) {
            *slot = sample.frame_ms;
        }
        let times = &mut times[..self.len];
        times.sort_unstable_by(f32::total_cmp);
        let rank = (fraction.clamp(0.0, 1.0) * (self.len - 1) as f32).round() as usize;
        Some(times[rank])
    }

    /// The frame rate the mean frame time works out to.
    #[must_use]
    pub fn fps(&self) -> Option<f32> {
        self.average_frame_ms()
            .filter(|ms| *ms > 0.0)
            .map(|ms| 1000.0 / ms)
    }
}

fn mean(values: impl Iterator<Item = f32>) -> Option<f32> {
    let (sum, count) = values.fold((0.0_f32, 0_u32), |(sum, count), v| (sum + v, count + 1));
    (count > 0).then(|| sum / count as f32)
}

/// What limits the frame rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// The GPU takes about the whole frame; a lower resolution helps.
    Gpu,
    /// The CPU takes about the whole frame; a lower resolution does not help.
    Cpu,
    /// Neither is near the frame time: the game is waiting on the display or a frame limit.
    Waiting,
    /// There is not enough to tell.
    Unknown,
}

/// The share of the frame time that counts as "about the whole frame".
const NEAR_WHOLE: f32 = 0.85;

/// Classifies what limits the frames in `window`.
///
/// Uses the GPU time when the game reports it. Without one, only a CPU-bound game can be told
/// apart: the rest is [`Bound::Unknown`], because a missing GPU time cannot show the GPU is the limit.
#[must_use]
pub fn classify<const N: usize>(window: &FrameWindow<N>) -> Bound {
    let (Some(frame), Some(cpu)) = (window.average_frame_ms(), window.average_cpu_ms()) else {
        return Bound::Unknown;
    };
    if frame <= 0.0 {
        return Bound::Unknown;
    }
    match window.average_gpu_ms() {
        Some(gpu) if gpu >= frame * NEAR_WHOLE => Bound::Gpu,
        _ if cpu >= frame * NEAR_WHOLE => Bound::Cpu,
        Some(_) => Bound::Waiting,
        None => Bound::Unknown,
    }
}

/// The frame time to expect after changing the resolution scale from `from` to `to` (percent),
/// when CPU and GPU work overlap: the longer of the CPU time and the GPU time scaled by the change
/// in pixel count. The GPU part is assumed to be pixel-bound, which is an estimate.
#[must_use]
pub fn projected_frame_ms(cpu_ms: f32, gpu_ms: f32, from: u32, to: u32) -> f32 {
    let ratio = to as f32 / from.max(1) as f32;
    cpu_ms.max(gpu_ms * ratio * ratio)
}

/// The best frame rate any resolution can reach given the CPU time per frame: the limit of
/// lowering the resolution towards nothing.
#[must_use]
pub fn fps_ceiling(cpu_ms: f32) -> Option<f32> {
    (cpu_ms > 0.0).then(|| 1000.0 / cpu_ms)
}

/// How the governor behaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// The frame rate to hold.
    pub target_fps: f32,
    /// The lowest scale, in percent.
    pub floor: u32,
    /// The highest scale, in percent.
    pub ceiling: u32,
    /// The most one decision may lower the scale by, in percent points.
    pub max_step_down: u32,
    /// How far one decision raises the scale, in percent points.
    pub step_up: u32,
    /// How many updates must pass after a change before the next one, so the window fills with
    /// frames drawn at the new scale.
    pub settle_updates: u32,
    /// The share of the target frame time tolerated either way before acting (0.1 is 10%).
    pub headroom: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            target_fps: 60.0,
            floor: 25,
            ceiling: 100,
            max_step_down: 15,
            step_up: 5,
            settle_updates: 30,
            headroom: 0.12,
        }
    }
}

/// Why the governor decided what it did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The window has too few frames to judge.
    Warming,
    /// Within the headroom of the target.
    OnTarget,
    /// Too slow and GPU-bound, or of unknown cause: the scale was lowered.
    LoweredForGpu,
    /// Too slow but CPU-bound: a lower scale would cost picture quality and gain nothing.
    CpuBound,
    /// Too slow, already at the floor.
    AtFloor,
    /// Fast enough with room to spare: the scale was raised.
    Raised,
    /// Fast enough, already at the ceiling.
    AtCeiling,
    /// A change was made recently; waiting for frames drawn at the new scale.
    Settling,
}

/// A decision: the scale to use and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    /// The resolution scale, in percent.
    pub scale: u32,
    /// Why.
    pub reason: Reason,
}

/// Picks a resolution scale that holds a frame rate, changing it as little as it can.
#[derive(Clone, Debug)]
pub struct Governor {
    config: Config,
    scale: u32,
    updates_since_change: u32,
}

impl Governor {
    /// A governor starting at `start` percent, held inside the configured floor and ceiling.
    #[must_use]
    pub fn new(config: Config, start: u32) -> Self {
        let scale = start.clamp(config.floor.min(config.ceiling), config.ceiling);
        Self {
            config,
            scale,
            updates_since_change: u32::MAX / 2,
        }
    }

    /// The scale it currently asks for.
    #[must_use]
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// Looks at the latest frames and returns the scale to use. Call it once per frame, or less
    /// often; it never changes the scale twice within [`Config::settle_updates`] calls.
    ///
    /// The caller should clear `window` when the scale changes, or accept that the next few
    /// decisions mix frames from the old and new scale (the settle wait covers most of that).
    pub fn update<const N: usize>(&mut self, window: &FrameWindow<N>) -> Decision {
        self.updates_since_change = self.updates_since_change.saturating_add(1);
        let cfg = self.config;
        let decide = |scale, reason| Decision { scale, reason };
        let enough = window.len() >= (N / 2).clamp(1, 30);
        let (Some(p95), true) = (window.percentile_frame_ms(0.95), enough) else {
            return decide(self.scale, Reason::Warming);
        };
        let target_ms = 1000.0 / cfg.target_fps.max(1.0);
        let slow = p95 > target_ms * (1.0 + cfg.headroom);
        let fast = p95 < target_ms * (1.0 - cfg.headroom);
        let settled = self.updates_since_change >= cfg.settle_updates;

        if slow {
            if classify(window) == Bound::Cpu {
                return decide(self.scale, Reason::CpuBound);
            }
            if self.scale <= cfg.floor {
                return decide(self.scale, Reason::AtFloor);
            }
            if !settled {
                return decide(self.scale, Reason::Settling);
            }
            // The GPU part scales with pixels, so the scale that hits the target is the square
            // root of the ratio. Without a GPU time the whole frame stands in for it.
            let gpu_ms = window
                .average_gpu_ms()
                .or_else(|| window.average_frame_ms())
                .unwrap_or(p95);
            let wanted = self.scale as f32
                * (target_ms * (1.0 - cfg.headroom * 0.5) / gpu_ms.max(0.001)).sqrt();
            let lowest_step = self.scale.saturating_sub(cfg.max_step_down);
            let next = (wanted as u32)
                .max(lowest_step)
                .max(cfg.floor)
                .min(self.scale - 1);
            self.scale = next;
            self.updates_since_change = 0;
            return decide(next, Reason::LoweredForGpu);
        }
        if fast {
            if self.scale >= cfg.ceiling {
                return decide(self.scale, Reason::AtCeiling);
            }
            if self.updates_since_change < cfg.settle_updates.saturating_mul(2) {
                return decide(self.scale, Reason::Settling);
            }
            let next = (self.scale + cfg.step_up).min(cfg.ceiling);
            // Raise only if the frame would still make the target at the higher scale.
            let cpu = window.average_cpu_ms().unwrap_or(0.0);
            let gpu = window
                .average_gpu_ms()
                .or_else(|| window.average_frame_ms())
                .unwrap_or(0.0);
            if projected_frame_ms(cpu, gpu, self.scale, next)
                > target_ms * (1.0 - cfg.headroom * 0.5)
            {
                return decide(self.scale, Reason::OnTarget);
            }
            self.scale = next;
            self.updates_since_change = 0;
            return decide(next, Reason::Raised);
        }
        decide(self.scale, Reason::OnTarget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(frame_ms: f32, cpu_ms: f32, gpu_ms: Option<f32>) -> FrameSample {
        FrameSample {
            frame_ms,
            cpu_ms,
            gpu_ms,
        }
    }

    /// One frame of a game whose CPU and GPU work overlap, the GPU part following the pixel count.
    fn frame(cpu: f32, gpu_at_full: f32, scale: u32) -> FrameSample {
        let gpu = gpu_at_full * (scale as f32 / 100.0).powi(2);
        sample(cpu.max(gpu), cpu, Some(gpu))
    }

    /// Runs the governor over a steady workload, returning the scale chosen at each frame.
    fn run(
        governor: &mut Governor,
        window: &mut FrameWindow<60>,
        cpu: f32,
        gpu_at_full: f32,
        frames: usize,
    ) -> Vec<u32> {
        (0..frames)
            .map(|_| {
                window.push(frame(cpu, gpu_at_full, governor.scale()));
                governor.update(window).scale
            })
            .collect()
    }

    #[test]
    fn a_window_keeps_only_the_latest_frames() {
        let mut window = FrameWindow::<4>::new();
        for ms in [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] {
            window.push(sample(ms, 0.0, None));
        }
        assert_eq!(window.len(), 4);
        assert_eq!(window.average_frame_ms(), Some(4.5), "3, 4, 5 and 6 remain");
        assert_eq!(window.percentile_frame_ms(0.0), Some(3.0));
        assert_eq!(window.percentile_frame_ms(1.0), Some(6.0));
    }

    #[test]
    fn an_empty_window_has_no_statistics() {
        let window = FrameWindow::<8>::new();
        assert!(window.is_empty());
        assert_eq!(window.average_frame_ms(), None);
        assert_eq!(window.percentile_frame_ms(0.5), None);
        assert_eq!(window.fps(), None);
        assert_eq!(classify(&window), Bound::Unknown);
    }

    #[test]
    fn the_95th_percentile_shows_a_stutter_the_average_hides() {
        let mut window = FrameWindow::<20>::new();
        for i in 0..20 {
            window.push(sample(if i == 19 { 100.0 } else { 10.0 }, 5.0, None));
        }
        assert!(window.average_frame_ms().unwrap() < 15.0);
        assert_eq!(window.percentile_frame_ms(1.0), Some(100.0));
        assert_eq!(window.percentile_frame_ms(0.5), Some(10.0));
    }

    #[test]
    fn what_limits_the_frame_is_read_from_the_cpu_and_gpu_times() {
        let fill = |cpu, gpu: Option<f32>, frame| {
            let mut w = FrameWindow::<10>::new();
            for _ in 0..10 {
                w.push(sample(frame, cpu, gpu));
            }
            classify(&w)
        };
        assert_eq!(fill(5.0, Some(30.0), 32.0), Bound::Gpu);
        assert_eq!(fill(30.0, Some(5.0), 32.0), Bound::Cpu);
        assert_eq!(
            fill(5.0, Some(5.0), 16.7),
            Bound::Waiting,
            "limited by a frame cap or vsync"
        );
        assert_eq!(fill(30.0, None, 32.0), Bound::Cpu);
        assert_eq!(
            fill(5.0, None, 32.0),
            Bound::Unknown,
            "no GPU time, so the GPU cannot be named"
        );
    }

    #[test]
    fn lowering_the_scale_only_shrinks_the_gpu_part() {
        // GPU 40 ms at 100%: 10 ms at 50%, but a 25 ms CPU part is a floor under every scale.
        assert_eq!(projected_frame_ms(8.0, 40.0, 100, 50), 10.0);
        assert_eq!(projected_frame_ms(25.0, 40.0, 100, 50), 25.0);
        assert_eq!(projected_frame_ms(25.0, 40.0, 100, 1), 25.0);
        assert_eq!(fps_ceiling(25.0), Some(40.0));
        assert_eq!(fps_ceiling(0.0), None);
    }

    #[test]
    fn a_gpu_bound_game_settles_at_a_scale_that_holds_the_target() {
        // 25 fps at 100% (40 ms of GPU), 8 ms of CPU, 60 fps wanted.
        let mut governor = Governor::new(Config::default(), 100);
        let mut window = FrameWindow::<60>::new();
        let scales = run(&mut governor, &mut window, 8.0, 40.0, 600);
        let last = frame(8.0, 40.0, governor.scale());
        assert!(
            last.frame_ms <= 1000.0 / 60.0 * 1.12,
            "holds 60 fps within headroom: {last:?}"
        );
        assert!(
            (55..=75).contains(&governor.scale()),
            "about 64%: {}",
            governor.scale()
        );
        let tail = &scales[scales.len() - 100..];
        let spread = tail.iter().max().unwrap() - tail.iter().min().unwrap();
        assert!(spread <= 5, "no hunting once settled: {tail:?}");
    }

    #[test]
    fn a_cpu_bound_game_keeps_its_picture() {
        // 25 ms of CPU caps the game at 40 fps at any resolution.
        let mut governor = Governor::new(Config::default(), 100);
        let mut window = FrameWindow::<60>::new();
        let scales = run(&mut governor, &mut window, 25.0, 10.0, 300);
        assert!(scales.iter().all(|s| *s == 100), "never lowered");
        assert_eq!(governor.update(&window).reason, Reason::CpuBound);
    }

    #[test]
    fn the_scale_never_goes_below_the_floor() {
        let mut governor = Governor::new(Config::default(), 100);
        let mut window = FrameWindow::<60>::new();
        let scales = run(&mut governor, &mut window, 5.0, 400.0, 900);
        assert_eq!(*scales.last().unwrap(), 25);
        assert!(scales.iter().all(|s| *s >= 25));
        assert_eq!(governor.update(&window).reason, Reason::AtFloor);
    }

    #[test]
    fn the_scale_comes_back_up_when_the_load_drops() {
        let mut governor = Governor::new(Config::default(), 100);
        let mut window = FrameWindow::<60>::new();
        run(&mut governor, &mut window, 8.0, 40.0, 600);
        let lowered = governor.scale();
        assert!(lowered < 80);
        let scales = run(&mut governor, &mut window, 4.0, 8.0, 2000);
        assert_eq!(
            *scales.last().unwrap(),
            100,
            "light scene: full resolution again"
        );
    }

    #[test]
    fn a_change_waits_for_frames_drawn_at_the_new_scale() {
        let mut governor = Governor::new(Config::default(), 100);
        let mut window = FrameWindow::<60>::new();
        let scales = run(&mut governor, &mut window, 8.0, 80.0, 200);
        let changes: Vec<usize> = scales
            .windows(2)
            .enumerate()
            .filter(|(_, w)| w[0] != w[1])
            .map(|(i, _)| i)
            .collect();
        assert!(
            changes.windows(2).all(|w| w[1] - w[0] >= 30),
            "changes at {changes:?}"
        );
    }

    #[test]
    fn it_does_not_judge_before_it_has_frames() {
        let mut governor = Governor::new(Config::default(), 100);
        let mut window = FrameWindow::<60>::new();
        window.push(frame(8.0, 80.0, 100));
        assert_eq!(
            governor.update(&window),
            Decision {
                scale: 100,
                reason: Reason::Warming
            }
        );
    }

    #[test]
    fn the_start_scale_is_held_inside_the_limits() {
        let config = Config {
            floor: 50,
            ceiling: 90,
            ..Config::default()
        };
        assert_eq!(Governor::new(config, 10).scale(), 50);
        assert_eq!(Governor::new(config, 200).scale(), 90);
    }
}
