//! 마우스 커서 그림: 코드로 그린다 (외부 그림 없음).
//!
//! 운영체제 커서 자리에 이 그림을 끼워 넣으므로 화면이 늦게 그려져도 커서는 늦지 않는다.
//! 0 화살표 (보통), 1 가리키는 손 (누를 수 있는 것 위), 2 쥔 손 (끄는 중).
//! 느낌: 크림색 몸 + 짙은 테두리 + 아래로 갈수록 옅은 금빛 + 부드러운 그늘.

use terrive_platform::CursorImage;

pub const ARROW: usize = 0;
pub const POINT: usize = 1;
pub const GRAB: usize = 2;

#[derive(Clone, Copy)]
struct P {
    x: f32,
    y: f32,
}

fn p(x: f32, y: f32) -> P {
    P { x, y }
}

fn seg(q: P, a: P, b: P) -> f32 {
    let (px, py) = (q.x - a.x, q.y - a.y);
    let (bx, by) = (b.x - a.x, b.y - a.y);
    let h = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
    ((px - bx * h).powi(2) + (py - by * h).powi(2)).sqrt()
}

fn rbox(q: P, c: P, hw: f32, hh: f32, r: f32) -> f32 {
    let dx = (q.x - c.x).abs() - hw + r;
    let dy = (q.y - c.y).abs() - hh + r;
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r
}

/// 다각형 거리 (안쪽 음수)
fn polygon(q: P, pts: &[P]) -> f32 {
    let mut d = f32::MAX;
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        d = d.min(seg(q, a, b));
        if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    if inside { -d } else { d }
}

/// 모양 거리 (단위: 0..1 칸, 왼쪽 위가 0)
fn shape(kind: usize, q: P) -> f32 {
    match kind {
        ARROW => polygon(
            q,
            &[
                p(0.06, 0.04),
                p(0.06, 0.74),
                p(0.22, 0.6),
                p(0.34, 0.88),
                p(0.46, 0.83),
                p(0.34, 0.56),
                p(0.55, 0.55),
            ],
        ),
        POINT => {
            let index = seg(q, p(0.34, 0.08), p(0.34, 0.5)) - 0.075;
            let folded = [0.48, 0.6, 0.71]
                .iter()
                .map(|x| seg(q, p(*x, 0.42), p(*x, 0.55)) - 0.07)
                .fold(f32::MAX, f32::min);
            let palm = rbox(q, p(0.52, 0.68), 0.25, 0.22, 0.12);
            let thumb = seg(q, p(0.26, 0.56), p(0.17, 0.44)) - 0.07;
            index.min(folded).min(palm).min(thumb)
        }
        _ => {
            let knuckles = [0.3, 0.43, 0.56, 0.69]
                .iter()
                .map(|x| seg(q, p(*x, 0.36), p(*x, 0.46)) - 0.075)
                .fold(f32::MAX, f32::min);
            let palm = rbox(q, p(0.5, 0.6), 0.27, 0.2, 0.12);
            let thumb = seg(q, p(0.2, 0.62), p(0.27, 0.5)) - 0.07;
            knuckles.min(palm).min(thumb)
        }
    }
}

/// 가리키는 점 (칸 비율)
fn hot(kind: usize) -> (f32, f32) {
    match kind {
        ARROW => (0.07, 0.05),
        POINT => (0.34, 0.03),
        _ => (0.5, 0.5),
    }
}

fn render(kind: usize, size: u32) -> CursorImage {
    let s = size as f32;
    let px = 1.0 / s;
    let outline = 1.4 * px * (s / 32.0).max(1.0);
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            // 2×2 표본으로 가장자리를 부드럽게
            let mut acc = [0.0f32; 4];
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let q = p((x as f32 + ox) * px, (y as f32 + oy) * px);
                let d = shape(kind, q);
                // 그늘: 오른쪽 아래로 조금, 흐리게
                let sd = shape(kind, p(q.x - 1.2 * px, q.y - 1.8 * px));
                let shadow = (1.0 - (sd + outline) / (3.0 * px)).clamp(0.0, 1.0) * 0.35;
                let body = (0.5 - d / px).clamp(0.0, 1.0);
                let ink = (0.5 - (d - outline) / px).clamp(0.0, 1.0);
                // 몸: 위는 크림, 아래로 갈수록 옅은 금빛
                let t = q.y.clamp(0.0, 1.0);
                let fill = [1.0 - 0.04 * t, 0.97 - 0.14 * t, 0.9 - 0.34 * t];
                let edge = [0.11, 0.08, 0.07];
                let mut c = [0.0, 0.0, 0.0, shadow];
                // 테두리 위에 몸
                for k in 0..3 {
                    c[k] = c[k] * (1.0 - ink) + edge[k] * ink;
                }
                c[3] = c[3] * (1.0 - ink) + ink;
                for k in 0..3 {
                    c[k] = c[k] * (1.0 - body) + fill[k] * body;
                }
                for k in 0..4 {
                    acc[k] += c[k] * 0.25;
                }
            }
            let i = ((y * size + x) * 4) as usize;
            let a = acc[3];
            for k in 0..3 {
                // 그늘만 있는 곳은 검게 (곧은 알파)
                let v = if a > 0.0 { acc[k] / a } else { 0.0 };
                rgba[i + k] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            rgba[i + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    let (hx, hy) = hot(kind);
    CursorImage {
        rgba,
        width: size as u16,
        height: size as u16,
        hot_x: ((hx * s) as u16).min(size as u16 - 1),
        hot_y: ((hy * s) as u16).min(size as u16 - 1),
    }
}

/// 커서 그림들 (화면 배율에 맞춘 크기)
pub fn make(scale: f64) -> Vec<CursorImage> {
    let size = ((30.0 * scale).round() as u32).clamp(24, 96);
    [ARROW, POINT, GRAB]
        .into_iter()
        .map(|k| render(k, size))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors_have_a_body_and_clear_corners() {
        for img in make(1.0) {
            let n = img.width as usize * img.height as usize;
            let opaque = img.rgba.chunks(4).filter(|c| c[3] > 200).count();
            assert!(opaque > n / 12 && opaque < n / 2, "{opaque}/{n}");
            // 오른쪽 아래 구석은 비어 있다
            assert_eq!(img.rgba[(n - 1) * 4 + 3], 0);
            assert!(img.hot_x < img.width && img.hot_y < img.height);
        }
        // CURSOR_PNG=경로 를 주면 세 커서를 나란히 저장한다 (눈으로 확인용)
        if let Ok(path) = std::env::var("CURSOR_PNG") {
            let imgs = make(3.0);
            let (w, h) = (imgs[0].width as usize, imgs[0].height as usize);
            let mut out = vec![0u8; w * 3 * h * 4];
            for (k, img) in imgs.iter().enumerate() {
                for y in 0..h {
                    for x in 0..w {
                        let s = (y * w + x) * 4;
                        let d = (y * w * 3 + k * w + x) * 4;
                        // 회색 바탕에 얹어 저장
                        let a = img.rgba[s + 3] as f32 / 255.0;
                        for c in 0..3 {
                            out[d + c] = (img.rgba[s + c] as f32 * a + 120.0 * (1.0 - a)) as u8;
                        }
                        out[d + 3] = 255;
                    }
                }
            }
            std::fs::write(
                path,
                terrive_render::png::encode_rgba(w as u32 * 3, h as u32, &out),
            )
            .unwrap();
        }
    }
}
