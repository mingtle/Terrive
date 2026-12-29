//! 시간대별 하늘·빛 색. 밝고 채도 높은 동화풍 팔레트.

use terrive_core::WorldClock;
use terrive_math::{Vec3, smoothstep};
use terrive_render::{Lighting, PostSettings, Rgb};

struct Palette {
    sky_top: Vec3,
    sky_horizon: Vec3,
    light: Vec3,
    shadow: Vec3,
    ground_ambient: Vec3,
}

const DAY: Palette = Palette {
    sky_top: Vec3::new(0.075, 0.30, 0.86),
    sky_horizon: Vec3::new(0.48, 0.77, 1.00),
    light: Vec3::new(1.00, 0.955, 0.85),
    shadow: Vec3::new(0.30, 0.38, 0.66),
    ground_ambient: Vec3::new(0.30, 0.40, 0.24),
};

const SUNSET: Palette = Palette {
    sky_top: Vec3::new(0.17, 0.25, 0.68),
    sky_horizon: Vec3::new(1.00, 0.56, 0.36),
    light: Vec3::new(1.00, 0.70, 0.42),
    shadow: Vec3::new(0.42, 0.32, 0.62),
    ground_ambient: Vec3::new(0.36, 0.26, 0.28),
};

const NIGHT: Palette = Palette {
    sky_top: Vec3::new(0.008, 0.022, 0.085),
    sky_horizon: Vec3::new(0.045, 0.105, 0.24),
    light: Vec3::new(0.40, 0.58, 1.00),
    shadow: Vec3::new(0.05, 0.08, 0.21),
    ground_ambient: Vec3::new(0.025, 0.045, 0.085),
};

fn mix(a: &Palette, b: &Palette, t: f32) -> Palette {
    Palette {
        sky_top: a.sky_top.lerp(b.sky_top, t),
        sky_horizon: a.sky_horizon.lerp(b.sky_horizon, t),
        light: a.light.lerp(b.light, t),
        shadow: a.shadow.lerp(b.shadow, t),
        ground_ambient: a.ground_ambient.lerp(b.ground_ambient, t),
    }
}

/// 실내: 시간과 상관없이 밝고 따뜻한 조명. 방 밖은 부드러운 단색 배경.
pub fn indoor_lighting() -> Lighting {
    Lighting {
        sun_dir: Vec3::new(0.35, 1.0, 0.55).normalize(),
        sun_intensity: 0.62,
        sun_color: [1.00, 0.94, 0.84],
        shadow_color: [0.55, 0.52, 0.66],
        sky_top: [0.30, 0.27, 0.36],
        sky_horizon: [0.52, 0.46, 0.52],
        ground_ambient: [0.35, 0.30, 0.25],
        fog_density: 0.0,
        outline_color: [0.04, 0.04, 0.08],
        show_sun_disc: false,
        outlines: false,
        shadow_strength: 0.55,
        cloud_cover: 0.0,
        wind: 0.0,
        post: PostSettings {
            bloom_strength: 0.5,
            vignette: 0.18,
            // 실내는 좁아 먼 곳이 없고, 구석 그늘이 더 잘 보인다
            depth_of_field: 0.0,
            saturation: 1.0,
            ambient_occlusion: 0.8,
            ..PostSettings::default()
        },
    }
}

/// 해 높이 (-1 ~ 1)
fn sun_elevation(hour: f64) -> f32 {
    (((hour - 6.0) / 24.0 * std::f64::consts::TAU) as f32).sin()
}

/// 밤인 정도 (0 낮 ~ 1 밤). 해 질 녘부터 창문과 가로등이 켜진다.
pub fn night_factor(hour: f64) -> f32 {
    1.0 - smoothstep(-0.08, 0.15, sun_elevation(hour))
}

pub fn lighting(clock: &WorldClock) -> Lighting {
    // 6시 동쪽 지평선 → 12시 머리 위 → 18시 서쪽 지평선
    let angle = ((clock.hour() - 6.0) / 24.0 * std::f64::consts::TAU) as f32;
    let elevation = angle.sin();
    let sun = Vec3::new(angle.cos(), elevation, 0.35).normalize();

    let day = smoothstep(-0.12, 0.22, elevation);
    let golden = 1.0 - smoothstep(0.0, 0.35, elevation.abs());
    let palette = mix(&mix(&NIGHT, &DAY, day), &SUNSET, golden * 0.75);

    // 밤에는 달빛이 반대편에서 비춘다
    let is_day = elevation > -0.02;
    let (dir, intensity) = if is_day {
        (sun, smoothstep(-0.02, 0.10, elevation))
    } else {
        (
            Vec3::new(-sun.x, -sun.y, sun.z).normalize(),
            0.55 * smoothstep(0.02, 0.15, -elevation),
        )
    };

    let rgb = |v: Vec3| -> Rgb { v.to_array() };
    Lighting {
        sun_dir: dir,
        sun_intensity: intensity,
        sun_color: rgb(palette.light),
        shadow_color: rgb(palette.shadow),
        sky_top: rgb(palette.sky_top),
        sky_horizon: rgb(palette.sky_horizon),
        ground_ambient: rgb(palette.ground_ambient),
        fog_density: 0.0016,
        outline_color: [0.04, 0.04, 0.08],
        show_sun_disc: true,
        outlines: false,
        // 그림자는 조금 옅게 (그늘 속도 하늘빛이 비쳐 밝고 맑게)
        shadow_strength: 0.75,
        cloud_cover: 0.0,
        wind: 0.35,
        post: PostSettings {
            // 밤에는 불빛이 더 번진다
            bloom_strength: 0.32 + 0.12 * (1.0 - day),
            bloom_threshold: 1.6 - 0.8 * (1.0 - day),
            exposure: 0.95 + 0.25 * (1.0 - day),
            warmth: 0.2 + 0.35 * golden,
            // 햇살 줄기는 해가 낮을 때(아침·저녁) 가장 잘 보인다
            sun_rays: 0.3 * day + 0.6 * golden,
            // 화사한 그림 같은 색: 채도는 조금 높이고 대비는 살짝 눌러 그늘이 부드럽게
            saturation: 1.1,
            contrast: 1.04,
            ..PostSettings::default()
        },
    }
}
