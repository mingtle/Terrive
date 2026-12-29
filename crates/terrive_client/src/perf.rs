//! 성능 측정: 프레임마다 어디에 시간이 드는지 모아 1초마다 평균을 낸다.
//! F3으로 화면에 보이고, `--bench 초`로 실행하면 기록을 찍고 끝낸다.

use terrive_render::{Anchor, FrameStats, Overlay, Text};

/// 한 프레임의 시간 (ms)
#[derive(Debug, Clone, Copy, Default)]
pub struct Sample {
    /// 지난 프레임부터 이번 프레임까지
    pub frame: f32,
    /// 월드 시스템 (입력, 통신, 움직임, 애니메이션)
    pub update: f32,
    /// 그릴 목록과 화면 글자 만들기
    pub scene: f32,
    /// 화면 버퍼 기다리기 (수직 동기화 대기 포함)
    pub acquire: f32,
    /// GPU 명령 만들기와 보내기
    pub encode: f32,
}

impl Sample {
    fn add(&mut self, o: &Sample) {
        self.frame += o.frame;
        self.update += o.update;
        self.scene += o.scene;
        self.acquire += o.acquire;
        self.encode += o.encode;
    }

    fn scaled(&self, k: f32) -> Sample {
        Sample {
            frame: self.frame * k,
            update: self.update * k,
            scene: self.scene * k,
            acquire: self.acquire * k,
            encode: self.encode * k,
        }
    }
}

/// 1초 동안의 요약
#[derive(Debug, Clone, Copy, Default)]
pub struct Summary {
    pub fps: f32,
    pub avg: Sample,
    /// 가장 오래 걸린 프레임 (ms)
    pub worst: f32,
    pub draws: u32,
    pub calls: u32,
}

impl Summary {
    pub fn line(&self) -> String {
        let a = &self.avg;
        format!(
            "FPS {:.0} · 프레임 {:.1}ms (최악 {:.1}) · 갱신 {:.2} · 장면 {:.2} · 명령 {:.2} · 대기 {:.1} · 물체 {} · 그리기 호출 {}",
            self.fps,
            a.frame,
            self.worst,
            a.update,
            a.scene,
            a.encode,
            a.acquire,
            self.draws,
            self.calls
        )
    }
}

#[derive(Default)]
pub struct Perf {
    pub show: bool,
    sum: Sample,
    worst: f32,
    frames: u32,
    elapsed: f32,
    pub last: Option<Summary>,
    /// 벤치마크: 전체 요약들
    pub history: Vec<Summary>,
}

impl Perf {
    pub fn new(show: bool) -> Self {
        Self {
            show,
            ..Default::default()
        }
    }

    /// 프레임 하나를 기록한다. 1초가 차면 요약을 돌려준다.
    pub fn record(&mut self, s: Sample, stats: FrameStats) -> Option<Summary> {
        self.sum.add(&s);
        self.worst = self.worst.max(s.frame);
        self.frames += 1;
        self.elapsed += s.frame / 1000.0;
        if self.elapsed < 1.0 {
            return None;
        }
        let n = self.frames as f32;
        let summary = Summary {
            fps: n / self.elapsed,
            avg: self.sum.scaled(1.0 / n),
            worst: self.worst,
            draws: stats.draws,
            calls: stats.draw_calls,
        };
        *self = Perf {
            show: self.show,
            last: Some(summary),
            history: std::mem::take(&mut self.history),
            ..Default::default()
        };
        self.history.push(summary);
        Some(summary)
    }

    /// 오른쪽 위 작은 프레임 수 (설정에서 켠다)
    pub fn draw_fps(&self, overlay: &mut Overlay, width: f32) {
        let Some(s) = self.last else { return };
        crate::ui::label_at(
            overlay,
            format!("{:.0} FPS", s.fps),
            width - 14.0,
            12.0,
            12.0,
            crate::ui::GOLD,
            (1.0, 0.5),
        );
    }

    /// 화면 아래쪽에 한 줄로 보인다
    pub fn draw(&self, overlay: &mut Overlay, height: f32) {
        if !self.show {
            return;
        }
        let line = self
            .last
            .map(|s| s.line())
            .unwrap_or_else(|| "성능 측정 중...".into());
        let mut t = Text::new(
            line,
            Anchor::Screen {
                x: 12.0,
                y: height - 52.0,
            },
            14.0,
            [1.0, 1.0, 0.85, 1.0],
        );
        t.background = Some([0.0, 0.0, 0.0, 0.55]);
        overlay.texts.push(t);
    }

    /// 벤치마크 결과: 처음 1초(준비)를 뺀 평균
    pub fn report(&self) -> Option<String> {
        let runs: Vec<&Summary> = self.history.iter().skip(1).collect();
        if runs.is_empty() {
            return None;
        }
        let n = runs.len() as f32;
        let mut avg = Sample::default();
        for s in &runs {
            avg.add(&s.avg);
        }
        let total = Summary {
            fps: runs.iter().map(|s| s.fps).sum::<f32>() / n,
            avg: avg.scaled(1.0 / n),
            worst: runs.iter().map(|s| s.worst).fold(0.0, f32::max),
            draws: runs.last()?.draws,
            calls: runs.last()?.calls,
        };
        Some(total.line())
    }
}

/// GPU 단계별 시간 한 줄 (합계 포함)
pub fn gpu_line(gpu: &[(&'static str, f32)]) -> String {
    let total: f32 = gpu.iter().map(|(_, ms)| ms).sum();
    let parts: Vec<String> = gpu.iter().map(|(l, ms)| format!("{l} {ms:.2}")).collect();
    format!("{} · 합 {total:.2}", parts.join(" · "))
}

/// 벤치마크 전체 기록: 프레임 시간 분포와 GPU 단계별 평균 (데우는 2초는 뺀다)
#[derive(Default)]
pub struct BenchLog {
    frames: Vec<f32>,
    seconds: u32,
    gpu: Vec<(&'static str, f32)>,
    gpu_seconds: u32,
    /// 움직이지 않는 그림자를 다시 그린 프레임 수
    redraws: u32,
}

impl BenchLog {
    const WARMUP: u32 = 2;

    pub fn frame(&mut self, ms: f32) {
        if self.seconds >= Self::WARMUP {
            self.frames.push(ms);
        }
    }

    pub fn shadow_redraw(&mut self, redraw: bool) {
        if redraw && self.seconds >= Self::WARMUP {
            self.redraws += 1;
        }
    }

    pub fn second(&mut self, _summary: &Summary, gpu: &[(&'static str, f32)]) {
        self.seconds += 1;
        if self.seconds <= Self::WARMUP || gpu.is_empty() {
            return;
        }
        if self.gpu.len() != gpu.len() {
            self.gpu = gpu.iter().map(|(l, _)| (*l, 0.0)).collect();
            self.gpu_seconds = 0;
        }
        for (s, (_, ms)) in self.gpu.iter_mut().zip(gpu) {
            s.1 += ms;
        }
        self.gpu_seconds += 1;
    }

    /// 끝에 찍을 줄들: 프레임 중간값·95%·99%·최악, GPU 단계별 평균
    pub fn report(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.frames.is_empty() {
            let mut f = self.frames.clone();
            f.sort_by(f32::total_cmp);
            let at = |q: f32| f[((f.len() - 1) as f32 * q).round() as usize];
            out.push(format!(
                "프레임 ms: 중간 {:.2} · 95% {:.2} · 99% {:.2} · 최악 {:.2} ({}프레임, 그림자 다시 그림 {})",
                at(0.5),
                at(0.95),
                at(0.99),
                f[f.len() - 1],
                f.len(),
                self.redraws
            ));
        }
        if self.gpu_seconds > 0 {
            let n = self.gpu_seconds as f32;
            let avg: Vec<(&'static str, f32)> = self.gpu.iter().map(|(l, s)| (*l, s / n)).collect();
            out.push(format!("GPU ms 평균: {}", gpu_line(&avg)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_each_second() {
        let mut perf = Perf::default();
        let frame = Sample {
            frame: 10.0,
            update: 1.0,
            ..Default::default()
        };
        let mut summaries = 0;
        for _ in 0..250 {
            if perf.record(frame, FrameStats::default()).is_some() {
                summaries += 1;
            }
        }
        assert_eq!(summaries, 2);
        let s = perf.last.unwrap();
        assert!((s.fps - 100.0).abs() < 1.0);
        assert!((s.avg.update - 1.0).abs() < 1e-4);
        assert!(perf.report().is_some());
    }
}
