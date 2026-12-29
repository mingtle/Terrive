//! 화면 꾸밈 공용: 색, 장식 선, 키 표시, 둥근 그림표 단추, 옆으로 옅어지는 띠.
//!
//! 화면 정보·메뉴·지도가 모두 같은 모양을 쓰도록 여기 모아 둔다.
//! 느낌: 짙은 반투명 바탕 + 크림색 글자 + 옅은 금빛 장식 (작고 촘촘하게).
//! 색은 선형 값이다 (화면은 sRGB): 짙은 바탕은 아주 작은 값이어야 짙게 보인다.

use terrive_render::{Anchor, Icon, Overlay, Panel, Rgba, Shape, ShapeKind, Text};

/// 글자 (크림)
pub const CREAM: Rgba = [0.95, 0.89, 0.76, 1.0];
/// 옅은 글자
pub const DIM: Rgba = [0.5, 0.47, 0.42, 1.0];
/// 금빛 강조
pub const GOLD: Rgba = [0.86, 0.6, 0.27, 1.0];
/// 바탕 (짙은 남회색)
pub const INK: Rgba = [0.008, 0.01, 0.016, 1.0];
/// 글자 그늘
pub const SHADOW: Rgba = [0.0, 0.0, 0.0, 0.55];

pub fn alpha(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}

/// 다른 크기로 그려 둔 판을 `k`배로 키워 (ox, oy)에 옮겨 담는다 (큰 화면에서도 같은 비율로 보이게)
pub fn place(out: &mut Overlay, mut from: Overlay, k: f32, (ox, oy): (f32, f32)) {
    for layer in std::mem::take(&mut from.layers) {
        let mut big = Overlay::default();
        place(&mut big, layer, k, (ox, oy));
        out.layers.push(big);
    }
    for mut p in from.panels {
        (p.x, p.y) = (ox + p.x * k, oy + p.y * k);
        p.width *= k;
        p.height *= k;
        p.radius *= k;
        p.border = p.border.map(|(c, w)| (c, w * k));
        out.panels.push(p);
    }
    for mut t in from.texts {
        if let Anchor::Screen { x, y } = &mut t.anchor {
            (*x, *y) = (ox + *x * k, oy + *y * k);
        }
        t.size *= k;
        t.max_width = t.max_width.map(|w| w * k);
        out.texts.push(t);
    }
    for mut s in from.shapes {
        (s.x, s.y) = (ox + s.x * k, oy + s.y * k);
        s.size *= k;
        out.shapes.push(s);
    }
    for mut i in from.icons {
        (i.x, i.y) = (ox + i.x * k, oy + i.y * k);
        i.size *= k;
        i.outline = i.outline.map(|(c, w)| (c, w * k));
        out.icons.push(i);
    }
}

/// 그늘 진 글자 (왼쪽 위 기준)
pub fn label(
    out: &mut Overlay,
    text: impl Into<String>,
    x: f32,
    y: f32,
    size: f32,
    color: Rgba,
) -> usize {
    let mut t = Text::new(text, Anchor::Screen { x, y }, size, color);
    t.shadow = Some(alpha(SHADOW, color[3]));
    out.texts.push(t);
    out.texts.len() - 1
}

/// 기준점을 정한 그늘 진 글자 (pivot: (0.5, 0.5)이면 가운데)
pub fn label_at(
    out: &mut Overlay,
    text: impl Into<String>,
    x: f32,
    y: f32,
    size: f32,
    color: Rgba,
    pivot: (f32, f32),
) {
    let i = label(out, text, x, y, size, color);
    out.texts[i].pivot = pivot;
}

/// 글자 폭 (px): 렌더러 글꼴로 잰다. 글꼴을 아직 읽지 않았으면 어림 (한글 1em, 영숫자 0.55em)
pub fn text_width(text: &str, size: f32) -> f32 {
    if let Some((w, _)) = terrive_render::text_size(text, size, None) {
        return w;
    }
    text.chars()
        .map(|c| {
            if c.is_ascii() {
                if c == ' ' { 0.3 } else { 0.56 }
            } else {
                0.98
            }
        })
        .sum::<f32>()
        * size
}

pub fn shape(out: &mut Overlay, kind: ShapeKind, x: f32, y: f32, size: f32, color: Rgba) {
    out.shapes.push(Shape {
        kind,
        x,
        y,
        size,
        direction: (0.0, -1.0),
        color,
    });
}

/// 가운데가 진하고 양 끝이 사라지는 가는 선 + 가운데 작은 마름모
pub fn ornament(out: &mut Overlay, x: f32, y: f32, width: f32, color: Rgba) {
    out.panels
        .push(Panel::new(x, y - 0.5, width, 1.0, color).fade(0.0, 1.0, 0.0));
    shape(out, ShapeKind::Diamond, x + width / 2.0, y, 4.0, color);
}

/// 왼쪽에서 시작해 오른쪽으로 사라지는 짙은 띠 (목록 줄, 알림 바탕)
pub fn band(out: &mut Overlay, x: f32, y: f32, width: f32, height: f32, strength: f32) {
    out.panels.push(
        Panel::new(x, y, width, height, alpha(INK, 0.72 * strength))
            .round(height.min(8.0))
            .fade(1.0, 0.75, 0.0),
    );
}

/// 양옆이 사라지는 짙은 띠 (가운데 알림)
pub fn band_center(out: &mut Overlay, cx: f32, y: f32, width: f32, height: f32) {
    out.panels
        .push(Panel::new(cx - width / 2.0, y, width, height, alpha(INK, 0.75)).fade(0.0, 1.0, 0.0));
}

/// 키 모양 표시 (왼쪽 위 기준). 그린 폭을 돌려준다
pub fn keycap(out: &mut Overlay, key: &str, x: f32, y: f32, size: f32) -> f32 {
    let h = size * 1.55;
    let w = (text_width(key, size) + size * 0.9).max(h);
    out.panels.push(
        Panel::new(x, y, w, h, [0.9, 0.86, 0.76, 0.95])
            .round(size * 0.35)
            .border([0.0, 0.0, 0.0, 0.35], 1.0),
    );
    let mut t = Text::new(
        key,
        Anchor::Screen {
            x: x + w / 2.0,
            y: y + h / 2.0,
        },
        size,
        [0.12, 0.12, 0.15, 1.0],
    );
    t.pivot = (0.5, 0.5);
    out.texts.push(t);
    w
}

/// 둥근 그림표 단추: 짙은 반투명 원 + 가는 고리 + 그림표. `key`가 있으면 아래에 작은 키 표시
pub fn icon_button(
    out: &mut Overlay,
    icon: Icon,
    x: f32,
    y: f32,
    radius: f32,
    key: Option<&str>,
    lit: bool,
) {
    shape(
        out,
        ShapeKind::Dot,
        x,
        y + 2.0,
        radius + 2.0,
        [0.0, 0.0, 0.0, 0.25],
    );
    shape(
        out,
        ShapeKind::Dot,
        x,
        y,
        radius,
        alpha(INK, if lit { 0.82 } else { 0.55 }),
    );
    let ring = if lit {
        alpha(GOLD, 0.95)
    } else {
        alpha(CREAM, 0.45)
    };
    shape(out, ShapeKind::Ring(1.6 / radius), x, y, radius, ring);
    out.icon(icon, x, y, radius * 1.05, if lit { GOLD } else { CREAM })
        .outline = Some(([0.0, 0.0, 0.0, 0.3], 1.0));
    if let Some(k) = key {
        let size = 10.0;
        let w = text_width(k, size) + size * 0.9;
        keycap(out, k, x - w.max(size * 1.55) / 2.0, y + radius - 6.0, size);
    }
}

/// 작은 금빛 마름모 글머리
pub fn bullet(out: &mut Overlay, x: f32, y: f32) {
    shape(out, ShapeKind::Diamond, x, y, 4.5, GOLD);
}

/// 큰 카드 (메뉴·창): 짙은 둥근 판 + 그늘 + 아주 옅은 테두리, 위에 금빛 장식 선
pub fn card(out: &mut Overlay, x: f32, y: f32, w: f32, h: f32) {
    out.panels.push(
        Panel::new(x, y, w, h, [0.011, 0.013, 0.02, 0.96])
            .round(14.0)
            .shadow(1.0)
            .border([0.95, 0.85, 0.6, 0.16], 1.0),
    );
}

/// 카드 머리: 그림표 + 제목 + 아래 장식 선. 머리 높이를 돌려준다
pub fn card_header(out: &mut Overlay, icon: Icon, title: &str, x: f32, y: f32, w: f32) -> f32 {
    out.icon(icon, x + 30.0, y + 30.0, 24.0, GOLD);
    label_at(out, title, x + 50.0, y + 30.0, 20.0, CREAM, (0.0, 0.5));
    ornament(out, x + 18.0, y + 56.0, w - 36.0, alpha(GOLD, 0.45));
    64.0
}

/// 둥근 글자 단추 (가운데에 글자). `hover`면 금빛 테두리가 진해진다
pub fn pill(out: &mut Overlay, text: &str, x: f32, y: f32, w: f32, h: f32, hover: bool) {
    out.panels.push(
        Panel::new(x, y, w, h, alpha(INK, if hover { 0.95 } else { 0.7 }))
            .round(h / 2.0)
            .border(alpha(GOLD, if hover { 0.95 } else { 0.45 }), 1.0),
    );
    label_at(
        out,
        text,
        x + w / 2.0,
        y + h / 2.0,
        13.0,
        if hover { GOLD } else { CREAM },
        (0.5, 0.5),
    );
}

/// 작은 둥근 닫기 단추 (가운데 x, y)
pub fn close_button(out: &mut Overlay, x: f32, y: f32, hover: bool) {
    shape(
        out,
        ShapeKind::Dot,
        x,
        y,
        12.0,
        alpha(INK, if hover { 0.95 } else { 0.5 }),
    );
    shape(
        out,
        ShapeKind::Ring(1.2 / 12.0),
        x,
        y,
        12.0,
        alpha(
            if hover { GOLD } else { CREAM },
            if hover { 0.9 } else { 0.3 },
        ),
    );
    out.icon(
        Icon::Close,
        x,
        y,
        11.0,
        if hover { GOLD } else { alpha(CREAM, 0.8) },
    );
}

/// 가로 막대: 채운 만큼 금빛, 끝에 둥근 손잡이. (x, cy)는 왼쪽 가운데, `k`는 0~1
pub fn bar(out: &mut Overlay, x: f32, cy: f32, w: f32, k: f32, lit: bool) {
    let k = k.clamp(0.0, 1.0);
    out.panels
        .push(Panel::new(x, cy - 2.5, w, 5.0, alpha(CREAM, 0.16)).round(2.5));
    if k > 0.0 {
        out.panels
            .push(Panel::new(x, cy - 2.5, w * k, 5.0, alpha(GOLD, 0.85)).round(2.5));
    }
    let r = if lit { 8.5 } else { 7.0 };
    shape(out, ShapeKind::Dot, x + w * k, cy, r, GOLD);
    shape(out, ShapeKind::Dot, x + w * k, cy, r * 0.42, INK);
}
