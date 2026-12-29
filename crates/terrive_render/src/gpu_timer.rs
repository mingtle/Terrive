//! GPU 시간 재기: 프레임 안 단계 사이에 GPU 시각을 찍어 단계마다 걸린 시간을 잰다.
//!
//! 그래픽 장치가 지원하면 늘 잰다 (3D 해상도를 저절로 맞추는 데 쓴다). 다 끝난 프레임의 값만
//! 기다리지 않고 읽는다. 환경 변수 `TERRIVE_GPU_TIMES`가 있으면 프레임마다 끝나기를 기다려 정확히 읽는다.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const MAX: u32 = 16;

/// 읽어 올 자리: 비었음 → 읽기를 부탁함 → 읽을 수 있음
const FREE: u8 = 0;
const WAITING: u8 = 1;
const READY: u8 = 2;

struct Slot {
    read: wgpu::Buffer,
    state: Arc<AtomicU8>,
    labels: Vec<&'static str>,
}

pub(crate) struct GpuTimer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: Vec<Slot>,
    /// 이번 프레임이 쓰는 자리 (모두 기다리는 중이면 이번에는 재지 않는다)
    using: Option<usize>,
    /// 프레임마다 끝나기를 기다린다
    exact: bool,
    labels: Vec<&'static str>,
    period_ns: f32,
    /// 마지막으로 잰 단계별 시간 (ms)
    pub last: Vec<(&'static str, f32)>,
    /// 평균을 내려고 모으는 단계별 합 (ms)과 프레임 수
    sums: Vec<(&'static str, f32)>,
    samples: u32,
}

/// 켤 수 있으면 요청할 기능
pub(crate) fn wanted(adapter: &wgpu::Adapter) -> wgpu::Features {
    let want = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    if adapter.features().contains(want) {
        want
    } else {
        wgpu::Features::empty()
    }
}

impl GpuTimer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        {
            return None;
        }
        let size = (MAX * 8) as u64;
        Some(Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("gpu times"),
                ty: wgpu::QueryType::Timestamp,
                count: MAX,
            }),
            resolve: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("gpu times resolve"),
                size,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            slots: (0..4)
                .map(|_| Slot {
                    read: device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("gpu times read"),
                        size,
                        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    }),
                    state: Arc::new(AtomicU8::new(FREE)),
                    labels: Vec::new(),
                })
                .collect(),
            using: None,
            exact: std::env::var_os("TERRIVE_GPU_TIMES").is_some(),
            labels: Vec::new(),
            period_ns: queue.get_timestamp_period(),
            last: Vec::new(),
            sums: Vec::new(),
            samples: 0,
        })
    }

    /// 여기까지 끝난 단계 이름을 붙여 시각을 찍는다 (첫 번째는 "시작")
    pub fn mark(&mut self, encoder: &mut wgpu::CommandEncoder, label: &'static str) {
        let i = self.labels.len() as u32;
        if i < MAX {
            encoder.write_timestamp(&self.set, i);
            self.labels.push(label);
        }
    }

    pub fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.using = None;
        let n = self.labels.len() as u32;
        let free = self
            .slots
            .iter()
            .position(|s| s.state.load(Ordering::Acquire) == FREE);
        let labels = std::mem::take(&mut self.labels);
        let Some(i) = free.filter(|_| n >= 2) else {
            return;
        };
        encoder.resolve_query_set(&self.set, 0..n, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.slots[i].read, 0, (n * 8) as u64);
        self.slots[i].labels = labels;
        self.using = Some(i);
    }

    /// 보낸 뒤: 읽기를 부탁하고, 그사이 끝난 프레임의 시간을 읽는다
    pub fn collect(&mut self, device: &wgpu::Device) {
        if let Some(i) = self.using.take() {
            let slot = &self.slots[i];
            let state = slot.state.clone();
            state.store(WAITING, Ordering::Release);
            slot.read.slice(..(slot.labels.len() * 8) as u64).map_async(
                wgpu::MapMode::Read,
                move |r| {
                    state.store(if r.is_ok() { READY } else { FREE }, Ordering::Release);
                },
            );
        }
        let _ = device.poll(if self.exact {
            wgpu::PollType::Wait
        } else {
            wgpu::PollType::Poll
        });
        for i in 0..self.slots.len() {
            if self.slots[i].state.load(Ordering::Acquire) == READY {
                self.take(i);
            }
        }
    }

    fn take(&mut self, i: usize) {
        let slot = &self.slots[i];
        let n = slot.labels.len();
        {
            let data = slot.read.slice(..(n * 8) as u64).get_mapped_range();
            let ticks: Vec<u64> = data
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| u64::from_le_bytes(*c))
                .collect();
            self.last = (1..n)
                .map(|k| {
                    let dt = ticks[k].saturating_sub(ticks[k - 1]) as f32 * self.period_ns / 1e6;
                    (slot.labels[k], dt)
                })
                .collect();
        }
        slot.read.unmap();
        slot.state.store(FREE, Ordering::Release);
        // 평균: 단계 이름이 같을 때만 더한다 (바뀌면 새로 모은다)
        let same = self.sums.len() == self.last.len()
            && self.sums.iter().zip(&self.last).all(|(a, b)| a.0 == b.0);
        if !same {
            self.sums = self.last.iter().map(|(l, _)| (*l, 0.0)).collect();
            self.samples = 0;
        }
        for (s, (_, ms)) in self.sums.iter_mut().zip(&self.last) {
            s.1 += ms;
        }
        self.samples += 1;
    }

    /// 지난번 부른 뒤로 모은 단계별 평균 (ms). 부르면 다시 모은다
    pub fn take_average(&mut self) -> Vec<(&'static str, f32)> {
        let n = self.samples.max(1) as f32;
        let out = self.sums.iter().map(|(l, s)| (*l, s / n)).collect();
        for s in &mut self.sums {
            s.1 = 0.0;
        }
        self.samples = 0;
        out
    }
}
