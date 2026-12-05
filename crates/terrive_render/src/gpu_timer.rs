//! GPU 시간 재기: 프레임 안 단계 사이에 GPU 시각을 찍어 단계마다 걸린 시간을 잰다.
//!
//! 환경 변수 `TERRIVE_GPU_TIMES`가 있고 그래픽 장치가 지원할 때만 켠다 (재는 동안 CPU가
//! GPU를 기다리므로 평소에는 끈다).

const MAX: u32 = 16;

pub(crate) struct GpuTimer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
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
    if std::env::var_os("TERRIVE_GPU_TIMES").is_some() && adapter.features().contains(want) {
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
            read: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("gpu times read"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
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

    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        let n = self.labels.len() as u32;
        if n < 2 {
            return;
        }
        encoder.resolve_query_set(&self.set, 0..n, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, (n * 8) as u64);
    }

    /// 보낸 뒤 GPU가 끝나기를 기다려 시간을 읽는다
    pub fn collect(&mut self, device: &wgpu::Device) {
        let n = self.labels.len();
        if n < 2 {
            self.labels.clear();
            return;
        }
        let slice = self.read.slice(..(n * 8) as u64);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::PollType::Wait);
        {
            let data = slice.get_mapped_range();
            let ticks: Vec<u64> = data
                .as_chunks::<8>()
                .0
                .iter()
                .map(|c| u64::from_le_bytes(*c))
                .collect();
            self.last = (1..n)
                .map(|i| {
                    let dt = ticks[i].saturating_sub(ticks[i - 1]) as f32 * self.period_ns / 1e6;
                    (self.labels[i], dt)
                })
                .collect();
        }
        self.read.unmap();
        self.labels.clear();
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
