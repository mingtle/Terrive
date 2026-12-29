//! 날씨 효과: 하늘·빛을 흐리게 하고, 바깥에서는 카메라 둘레에 빗줄기·눈송이를 그린다.
//! 날씨 자체는 날짜·시각으로 정해진다 (terrive_shared::weather).

use terrive_math::{Mat4, Vec3};
use terrive_render::{Draw, Lighting, Rgb};
use terrive_shared::season::Season;
use terrive_shared::weather::WeatherNow;

use crate::Meshes;

/// 빗줄기·눈송이가 생기는 상자 (카메라가 보는 곳 둘레 ±HALF, 높이 HEIGHT)
const HALF: f32 = 16.0;
const HEIGHT: f32 = 14.0;
const MAX_DROPS: usize = 500;
const MAX_FLAKES: usize = 400;
/// 눈앞(m)의 것은 그리지 않는다 (굵은 막대처럼 보인다)
const NEAR: f32 = 4.5;
const SEASON_LEAVES: u32 = 90;
const RAIN: Rgb = [0.70, 0.80, 0.98];
const SNOW: Rgb = [1.0, 1.0, 1.0];
const OVERCAST: [f32; 3] = [0.58, 0.62, 0.68];

fn hash(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

fn toward(c: Rgb, to: [f32; 3], t: f32) -> Rgb {
    [
        c[0] + (to[0] - c[0]) * t,
        c[1] + (to[1] - c[1]) * t,
        c[2] + (to[2] - c[2]) * t,
    ]
}

fn scale(c: Rgb, s: f32) -> Rgb {
    [c[0] * s, c[1] * s, c[2] * s]
}

/// 바깥 조명에 구름·비·눈을 반영한다
pub fn apply(lighting: &mut Lighting, w: &WeatherNow) {
    let clouds = w.clouds;
    // 하늘은 회색 쪽으로, 밝기는 원래 밝기를 따라간다 (밤에는 어두운 채로)
    let bright = |c: Rgb| (c[0] + c[1] + c[2]) / 3.0;
    let gray = |c: Rgb| {
        let b = bright(c) / bright(OVERCAST).max(1e-3);
        scale(OVERCAST, b.min(1.1))
    };
    lighting.sky_top = toward(lighting.sky_top, gray(lighting.sky_top), clouds * 0.8);
    lighting.sky_horizon = toward(
        lighting.sky_horizon,
        gray(lighting.sky_horizon),
        clouds * 0.7,
    );
    lighting.sun_intensity *= 1.0 - clouds * 0.55;
    // 흐리면 그림자가 흐려진다
    lighting.shadow_strength *= 1.0 - clouds * 0.75;
    lighting.shadow_color = toward(
        lighting.shadow_color,
        gray(lighting.shadow_color),
        clouds * 0.4,
    );
    if clouds > 0.5 {
        lighting.show_sun_disc = false;
    }
    lighting.cloud_cover = clouds;
    lighting.wind = lighting
        .wind
        .max(0.35 + w.rain * 0.5 + w.snow * 0.2 + clouds * 0.15);
    lighting.post.saturation -= clouds * 0.12;
    let wet = w.rain.max(w.snow);
    lighting.fog_density += wet * 0.012 + clouds * 0.003;
    if w.snow > 0.0 {
        // 눈이 쌓인 듯 바닥 반사가 밝아진다
        lighting.ground_ambient = toward(lighting.ground_ambient, [0.45, 0.48, 0.55], w.snow * 0.5);
    }
}

/// 빗줄기·눈송이 그리기. `seconds`는 계속 늘어나는 시간(초).
pub fn particles(
    w: &WeatherNow,
    center: Vec3,
    eye: Vec3,
    seconds: f64,
    meshes: &Meshes,
    out: &mut Vec<Draw>,
) {
    // 상자를 격자에 고정해서 카메라가 움직여도 빗줄기가 따라 미끄러지지 않게 한다
    let cell = HALF * 2.0;
    let wrap = |v: f32, origin: f32| origin + (v - origin).rem_euclid(cell) - HALF;
    let drops = (MAX_DROPS as f32 * w.rain) as u32;
    for i in 0..drops {
        let speed = 14.0 + hash(i, 3) * 4.0;
        let fall =
            ((seconds * speed as f64 + hash(i, 4) as f64 * HEIGHT as f64) % HEIGHT as f64) as f32;
        let x = wrap(hash(i, 1) * cell, center.x);
        let z = wrap(hash(i, 2) * cell, center.z);
        let position = Vec3::new(x, HEIGHT - fall, z);
        if (position - eye).length() < NEAR {
            continue;
        }
        out.push(Draw {
            mesh: meshes.cube,
            transform: Mat4::from_translation(position)
                * Mat4::from_scale(Vec3::new(0.025, 0.55, 0.025)),
            color: RAIN,
            outline: false,
            glow: 0.3,
            surface: terrive_render::Surface::Solid,
            material: terrive_render::Material::Plain,
            skin: None,
        });
    }
    let flakes = (MAX_FLAKES as f32 * w.snow) as u32;
    for i in 0..flakes {
        let speed = 1.2 + hash(i, 13) * 0.8;
        let t = seconds + hash(i, 14) as f64 * 100.0;
        let fall = ((t * speed as f64) % HEIGHT as f64) as f32;
        let sway = (t as f32 * (0.8 + hash(i, 15))).sin() * 0.4;
        let x = wrap(hash(i, 11) * cell + sway, center.x);
        let z = wrap(hash(i, 12) * cell, center.z);
        let position = Vec3::new(x, HEIGHT - fall, z);
        if (position - eye).length() < NEAR {
            continue;
        }
        out.push(Draw {
            mesh: meshes.sphere,
            transform: Mat4::from_translation(position) * Mat4::from_scale(Vec3::splat(0.09)),
            color: SNOW,
            outline: false,
            glow: 0.5,
            surface: terrive_render::Surface::Solid,
            material: terrive_render::Material::Plain,
            skin: None,
        });
    }
}

/// 봄에는 꽃잎, 가을에는 낙엽이 드문드문 날린다 (비나 눈이 오면 쉰다)
pub fn season_particles(
    season: Season,
    w: &WeatherNow,
    center: Vec3,
    eye: Vec3,
    seconds: f64,
    meshes: &Meshes,
    out: &mut Vec<Draw>,
) {
    let colors: [Rgb; 3] = match season {
        Season::Spring => [[1.0, 0.72, 0.80], [1.0, 0.82, 0.88], [0.98, 0.62, 0.72]],
        Season::Autumn => [[0.86, 0.42, 0.14], [0.90, 0.62, 0.18], [0.70, 0.26, 0.12]],
        _ => return,
    };
    if w.rain.max(w.snow) > 0.1 {
        return;
    }
    let cell = HALF * 2.0;
    let wrap = |v: f32, origin: f32| origin + (v - origin).rem_euclid(cell) - HALF;
    let size = if season == Season::Spring {
        0.055
    } else {
        0.09
    };
    for i in 0..SEASON_LEAVES {
        let t = seconds + hash(i, 24) as f64 * 100.0;
        let speed = 0.5 + hash(i, 23) * 0.4;
        let fall = ((t * speed as f64) % HEIGHT as f64) as f32;
        let drift = (t % 1000.0) as f32 * 0.5;
        let sway = ((t % 1000.0) as f32 * (0.9 + hash(i, 25))).sin() * 0.7;
        let position = Vec3::new(
            wrap(hash(i, 21) * cell + sway + drift, center.x),
            HEIGHT - fall,
            wrap(hash(i, 22) * cell, center.z),
        );
        if (position - eye).length() < NEAR {
            continue;
        }
        let spin = (t % 1000.0) as f32 * (1.0 + hash(i, 26) * 2.0);
        out.push(Draw {
            mesh: meshes.sphere,
            transform: Mat4::from_translation(position)
                * Mat4::from_rotation_y(spin)
                * Mat4::from_rotation_x(spin * 0.7)
                * Mat4::from_scale(Vec3::new(size, size * 0.12, size * 1.5)),
            color: colors[i as usize % colors.len()],
            outline: false,
            glow: 0.15,
            surface: terrive_render::Surface::Solid,
            material: terrive_render::Material::Plain,
            skin: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clouds_dim_the_sun() {
        let mut l = crate::environment::lighting(&terrive_shared::new_world_clock());
        let before = l.sun_intensity;
        apply(
            &mut l,
            &WeatherNow {
                kind: terrive_shared::weather::Weather::Rain,
                clouds: 1.0,
                rain: 1.0,
                snow: 0.0,
            },
        );
        assert!(l.sun_intensity < before || before == 0.0);
        assert!(!l.show_sun_disc);
    }
}
