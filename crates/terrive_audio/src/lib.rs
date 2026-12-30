//! 소리: 장치 열기(cpal을 감쌈), 녹음 읽기(lewton을 감쌈), 섞기(mixer), 방 울림(room), 소리 만들기(synth).
//!
//! cpal과 lewton은 이 크레이트 밖으로 노출하지 않는다.

pub mod mixer;
pub mod recording;
mod room;
pub mod synth;

use std::sync::mpsc::{Sender, channel};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

pub use mixer::{Bus, Command, Mixer, OPEN, Play, Sound};

/// 소리의 표본 빠르기 (장치가 다르면 섞을 때 맞춘다)
pub const RATE: u32 = 44_100;

/// 열린 소리 장치. 버리면 소리가 멈춘다.
pub struct Audio {
    commands: Sender<Command>,
    /// 스피커 없이 만들었으면 None
    _stream: Option<cpal::Stream>,
}

impl Audio {
    /// 기본 출력 장치를 연다. 스피커가 없으면 오류 (게임은 소리 없이 돌아가면 된다)
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("소리 장치가 없습니다")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let (commands, inbox) = channel();
        let mixer = Mixer::new(config.sample_rate, inbox);
        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, config, mixer),
            SampleFormat::I16 => build::<i16>(&device, config, mixer),
            SampleFormat::I32 => build::<i32>(&device, config, mixer),
            SampleFormat::U16 => build::<u16>(&device, config, mixer),
            SampleFormat::U8 => build::<u8>(&device, config, mixer),
            other => return Err(format!("지원하지 않는 소리 형식: {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            commands,
            _stream: Some(stream),
        })
    }

    /// 스피커로 내보내지 않고 섞인 소리를 직접 받는다 (시험용)
    pub fn offline() -> (Self, Mixer) {
        let (commands, inbox) = channel();
        let audio = Self {
            commands,
            _stream: None,
        };
        (audio, Mixer::new(RATE, inbox))
    }

    pub fn send(&self, command: Command) {
        // 장치가 사라졌으면 조용히 버린다
        let _ = self.commands.send(command);
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut mixer: Mixer,
) -> Result<cpal::Stream, String> {
    let channels = config.channels.max(1) as usize;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                mixer.receive();
                for frame in data.chunks_mut(channels) {
                    let [l, r] = mixer.next_frame();
                    if let [only] = frame {
                        *only = T::from_sample((l + r) * 0.5);
                        continue;
                    }
                    for (i, out) in frame.iter_mut().enumerate() {
                        *out = T::from_sample(match i {
                            0 => l,
                            1 => r,
                            _ => 0.0,
                        });
                    }
                }
            },
            |e| eprintln!("[audio] {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}
