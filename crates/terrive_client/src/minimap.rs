//! 지도: 왼쪽 아래 둥근 미니맵 (카메라가 보는 쪽이 위로 돌아간다)과 M으로 여는 큰 지도.
//!
//! 지도 그림은 공용 지도(길, 건물, 물, 나무)를 시작할 때 한 번 그려 렌더러에 올린다.
//! 매 프레임에는 보이는 자리·방향과 표시(나, 다른 사람, 가게·회사 같은 곳)만 정한다.

use terrive_core::ecs::World;
use terrive_math::Vec3;
use terrive_render::{
    Anchor, Icon, MAP_SIZE, MapView, Overlay, Panel, Rgba, Shape, ShapeKind, Text,
};

use crate::ui;
use terrive_shared::WORLD_HALF;
use terrive_shared::city::{self, District};
use terrive_shared::components::{InZone, Transform};
use terrive_shared::map::{BuildingKind, OUTDOOR, Rect, SharedMap, WorldMap, ZoneId};
use terrive_shared::worldgen::PropKind;

use crate::camera::OrbitCamera;
use crate::components::{CharacterLook, LocalPlayer};

/// 미니맵 반지름 (px)과 화면 가장자리에서 떨어진 거리
pub const RADIUS: f32 = 76.0;
const MARGIN: f32 = 24.0;
/// 미니맵 축척 (화면 1px = m)
const MINI_SCALE: f32 = 1.9;

/// 큰 지도를 열었는지
#[derive(Debug, Clone, Copy, Default)]
pub struct MapState {
    pub big: bool,
}

/// 미니맵이 보이는 곳 (바깥에서만)
pub fn visible(zone: ZoneId) -> bool {
    zone == OUTDOOR
}

/// 왼쪽 위 장소·시각 글이 시작하는 y (미니맵 아래)
pub fn status_top(zone: ZoneId) -> f32 {
    if visible(zone) {
        MARGIN + RADIUS * 2.0 + 18.0
    } else {
        18.0
    }
}

// ---------------------------------------------------------------- 지도 그림

const GRASS: [u8; 3] = [150, 178, 118];
const PARK: [u8; 3] = [118, 158, 98];
const TREE: [u8; 3] = [84, 128, 74];
const SIDEWALK: [u8; 3] = [214, 212, 206];
const STREET: [u8; 3] = [92, 96, 106];
const PATH: [u8; 3] = [232, 204, 150];
const SAND: [u8; 3] = [232, 214, 168];
const WATER: [u8; 3] = [98, 156, 206];
const SEA: [u8; 3] = [74, 128, 186];
const FIELD: [u8; 3] = [120, 176, 100];

fn building_color(kind: BuildingKind) -> [u8; 3] {
    match kind {
        BuildingKind::Tower => [168, 172, 186],
        BuildingKind::Office => [150, 170, 214],
        BuildingKind::House => [222, 194, 168],
        BuildingKind::Shop => [234, 206, 140],
    }
}

struct Canvas {
    px: Vec<u8>,
}

impl Canvas {
    fn to_px(v: f32) -> f32 {
        (v + WORLD_HALF) / (WORLD_HALF * 2.0) * MAP_SIZE as f32
    }

    fn set(&mut self, i: i32, j: i32, c: [u8; 3]) {
        let n = MAP_SIZE as i32;
        if (0..n).contains(&i) && (0..n).contains(&j) {
            let k = ((j * n + i) * 4) as usize;
            self.px[k..k + 3].copy_from_slice(&c);
            self.px[k + 3] = 255;
        }
    }

    fn rect(&mut self, r: Rect, c: [u8; 3]) {
        let (x0, x1) = (
            Self::to_px(r.min_x).round() as i32,
            Self::to_px(r.max_x).round() as i32,
        );
        let (z0, z1) = (
            Self::to_px(r.min_z).round() as i32,
            Self::to_px(r.max_z).round() as i32,
        );
        for j in z0..z1.max(z0 + 1) {
            for i in x0..x1.max(x0 + 1) {
                self.set(i, j, c);
            }
        }
    }

    fn circle(&mut self, center: Vec3, radius: f32, c: [u8; 3]) {
        let (cx, cz) = (Self::to_px(center.x), Self::to_px(center.z));
        let r = radius / (WORLD_HALF * 2.0) * MAP_SIZE as f32;
        for j in (cz - r).floor() as i32..=(cz + r).ceil() as i32 {
            for i in (cx - r).floor() as i32..=(cx + r).ceil() as i32 {
                let (dx, dz) = (i as f32 + 0.5 - cx, j as f32 + 0.5 - cz);
                if dx * dx + dz * dz <= r * r {
                    self.set(i, j, c);
                }
            }
        }
    }
}

fn shade(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|v| (v as f32 * k).clamp(0.0, 255.0) as u8)
}

/// 지도 그림 (MAP_SIZE × MAP_SIZE RGBA, 위가 북쪽)
pub fn image(map: &WorldMap) -> Vec<u8> {
    let n = MAP_SIZE as usize;
    let mut c = Canvas {
        px: vec![0; n * n * 4],
    };
    let full = Rect::new(-WORLD_HALF, -WORLD_HALF, WORLD_HALF, WORLD_HALF);
    c.rect(full, GRASS);
    c.rect(city::PARK, PARK);
    c.rect(
        Rect::new(-WORLD_HALF, city::BEACH_Z, WORLD_HALF, WORLD_HALF),
        SAND,
    );
    c.rect(
        Rect::new(-WORLD_HALF, city::SEA_Z, WORLD_HALF, WORLD_HALF),
        SEA,
    );
    c.rect(terrive_shared::play::FIELD, FIELD);
    for p in &map.props {
        if matches!(p.kind, PropKind::RoundTree { .. } | PropKind::Pine { .. }) {
            c.circle(p.position, 1.6 * p.size, TREE);
        }
    }
    c.circle(city::LAKE_CENTER, city::LAKE_RADIUS + 1.5, SAND);
    c.circle(city::LAKE_CENTER, city::LAKE_RADIUS, WATER);
    c.circle(
        terrive_shared::play::POND_CENTER,
        terrive_shared::play::POND_RADIUS,
        WATER,
    );
    for s in &map.streets {
        c.rect(s.grow(city::SIDEWALK), SIDEWALK);
    }
    for s in &map.streets {
        c.rect(*s, STREET);
    }
    for r in &map.roads {
        c.rect(*r, PATH);
    }
    for b in &map.buildings {
        let col = building_color(b.kind);
        c.rect(b.footprint, shade(col, 0.72));
        c.rect(b.footprint.grow(-1.2), col);
    }
    c.px
}

// ---------------------------------------------------------------- 그리기

const ME: Rgba = [1.0, 1.0, 1.0, 1.0];
const PEOPLE: Rgba = [0.35, 0.68, 1.0, 1.0];
const OFFICE: Rgba = [0.30, 0.55, 1.0, 1.0];
const SHOP: Rgba = [1.0, 0.78, 0.25, 1.0];
const FIELD_DOT: Rgba = [0.45, 0.85, 0.40, 1.0];
/// 큰 지도 오른쪽 범례 칸 폭
const LEGEND_W: f32 = 200.0;

/// 지도에 표시할 곳: (위치, 색, 이름, 멀어도 가장자리에 보일지)
fn places(map: &WorldMap) -> Vec<(Vec3, Rgba, &'static str, bool)> {
    let mut out = Vec::new();
    for b in &map.buildings {
        if b.kind == BuildingKind::Office && b.interior.is_some() {
            out.push((
                Vec3::new(b.door_x, 0.0, b.door_z()),
                OFFICE,
                b.sign.unwrap_or("회사"),
                true,
            ));
        }
    }
    for s in &map.shops {
        if let Some(at) = s.outside.or((s.zone == OUTDOOR).then_some(s.position)) {
            // 도시 가게는 가까울 때만, 마을 가게는 늘
            let village = city::district_at(at.x, at.z) == District::Village;
            out.push((at, SHOP, s.name, village));
        }
    }
    out.push((
        terrive_shared::play::FIELD.center(),
        FIELD_DOT,
        "운동장",
        true,
    ));
    out.push((
        terrive_shared::race::START,
        [1.0, 0.50, 0.25, 1.0],
        "달리기 출발",
        false,
    ));
    out
}

/// 장소 색에 맞는 그림표
fn place_icon(color: Rgba) -> Icon {
    if color == OFFICE {
        Icon::Office
    } else if color == SHOP {
        Icon::Shop
    } else if color == FIELD_DOT {
        Icon::Ball
    } else {
        Icon::Flag
    }
}

/// 지도 표시: 짙은 동그라미 위에 그림표 (작으면 색 점만)
fn badge(out: &mut Overlay, x: f32, y: f32, r: f32, color: Rgba, icon: Option<Icon>, fade: f32) {
    ui::shape(
        out,
        ShapeKind::Dot,
        x,
        y + 1.0,
        r + 1.5,
        [0.0, 0.0, 0.0, 0.4 * fade],
    );
    ui::shape(out, ShapeKind::Dot, x, y, r, ui::alpha(ui::INK, 0.9 * fade));
    ui::shape(
        out,
        ShapeKind::Ring(1.4 / r),
        x,
        y,
        r,
        ui::alpha(color, fade),
    );
    if let Some(icon) = icon {
        out.icon(icon, x, y, r * 1.15, ui::alpha(color, fade));
    } else {
        ui::shape(out, ShapeKind::Dot, x, y, r * 0.45, ui::alpha(color, fade));
    }
}

pub fn draw(world: &World, zone: ZoneId, screen: (f32, f32), out: &mut Overlay) {
    if !visible(zone) {
        return;
    }
    let Some((_, t, _)) = world.query2::<Transform, LocalPlayer>().next() else {
        return;
    };
    let me = *t;
    let (w, h) = screen;
    let big = world.try_resource::<MapState>().is_some_and(|m| m.big);
    let camera_yaw = world.try_resource::<OrbitCamera>().map_or(0.0, |c| c.yaw);
    if big {
        // 큰 지도는 화면을 다 쓴다: 다른 화면 정보는 치운다
        out.clear();
    }
    let view = if big {
        let half = ((h - 150.0) * 0.5).min((w - LEGEND_W - 140.0) * 0.5);
        MapView {
            x: (w - LEGEND_W) / 2.0,
            y: h / 2.0 + 22.0,
            half_w: half,
            half_h: half,
            round: false,
            world: (0.0, 0.0),
            meters_per_px: WORLD_HALF / half,
            yaw: 0.0,
            map_half: WORLD_HALF,
            alpha: 1.0,
        }
    } else {
        MapView {
            x: MARGIN + RADIUS,
            y: MARGIN + RADIUS,
            half_w: RADIUS,
            half_h: RADIUS,
            round: true,
            world: (me.position.x, me.position.z),
            meters_per_px: MINI_SCALE,
            yaw: camera_yaw,
            map_half: WORLD_HALF,
            alpha: 0.95,
        }
    };
    if big {
        // 뒤를 어둡게 (왼쪽이 더 짙게), 위에 제목 띠
        out.panels
            .push(Panel::new(0.0, 0.0, w, h, [0.0, 0.002, 0.006, 0.95]).fade(1.0, 0.95, 0.9));
        out.icon(Icon::Map, 42.0, 40.0, 26.0, ui::GOLD);
        ui::label_at(out, "지도", 62.0, 40.0, 24.0, ui::CREAM, (0.0, 0.5));
        let here = city::district_at(me.position.x, me.position.z).name();
        ui::label_at(
            out,
            format!("지금 {here}"),
            128.0,
            42.0,
            14.0,
            ui::DIM,
            (0.0, 0.5),
        );
        ui::ornament(out, 24.0, 70.0, w - 48.0, ui::alpha(ui::GOLD, 0.35));
        // 닫기 (오른쪽 위는 단추 줄이 차지하므로 아래 가운데)
        let kw = ui::text_width("닫기", 13.0);
        let cap = ui::text_width("M", 13.0) + 13.0 * 0.9;
        let cap = cap.max(13.0 * 1.55);
        let total = cap + 6.0 + kw;
        let x0 = w / 2.0 - total / 2.0;
        ui::keycap(out, "M", x0, h - 30.0, 13.0);
        ui::label_at(
            out,
            "닫기",
            x0 + cap + 6.0,
            h - 20.0,
            13.0,
            ui::DIM,
            (0.0, 0.5),
        );
        // 지도 액자: 그늘 + 가는 금빛 테두리
        let (fx, fy, fs) = (
            view.x - view.half_w,
            view.y - view.half_h,
            view.half_w * 2.0,
        );
        out.panels.push(
            Panel::new(
                fx - 4.0,
                fy - 4.0,
                fs + 8.0,
                fs + 8.0,
                [0.01, 0.012, 0.018, 1.0],
            )
            .round(6.0)
            .shadow(1.0)
            .border(ui::alpha(ui::GOLD, 0.55), 1.0),
        );
        for (cx, cy) in [
            (fx - 4.0, fy - 4.0),
            (fx + fs + 4.0, fy - 4.0),
            (fx - 4.0, fy + fs + 4.0),
            (fx + fs + 4.0, fy + fs + 4.0),
        ] {
            ui::shape(out, ShapeKind::Diamond, cx, cy, 6.0, ui::GOLD);
        }
    } else {
        // 미니맵 테두리: 그늘, 짙은 고리, 금빛 가는 고리
        let (cx, cy) = (view.x, view.y);
        ui::shape(
            out,
            ShapeKind::Dot,
            cx,
            cy + 3.0,
            RADIUS + 9.0,
            [0.0, 0.0, 0.0, 0.3],
        );
        ui::shape(
            out,
            ShapeKind::Dot,
            cx,
            cy,
            RADIUS + 6.0,
            ui::alpha(ui::INK, 0.75),
        );
    }
    out.maps.push(view);
    if !big {
        let (cx, cy) = (view.x, view.y);
        ui::shape(
            out,
            ShapeKind::Ring(0.012),
            cx,
            cy,
            RADIUS + 0.5,
            ui::alpha(ui::GOLD, 0.8),
        );
        ui::shape(
            out,
            ShapeKind::Ring(0.018),
            cx,
            cy,
            RADIUS + 5.0,
            ui::alpha(ui::CREAM, 0.25),
        );
        // 동서남북 자리에 작은 마름모 (지도와 함께 돈다), 북쪽은 크게 + N
        for k in 0..4 {
            let (nx, ny) = view.to_screen(
                me.position.x + [0.0, 1.0, 0.0, -1.0][k],
                me.position.z + [-1.0, 0.0, 1.0, 0.0][k],
            );
            let (dx, dy) = (nx - cx, ny - cy);
            let d = (dx * dx + dy * dy).sqrt().max(1e-6);
            let (px, py) = (cx + dx / d * (RADIUS + 3.0), cy + dy / d * (RADIUS + 3.0));
            if k == 0 {
                ui::shape(
                    out,
                    ShapeKind::Diamond,
                    px,
                    py,
                    10.0,
                    ui::alpha(ui::INK, 0.95),
                );
                ui::shape(out, ShapeKind::Diamond, px, py, 8.5, ui::GOLD);
                let mut n = Text::new("N", Anchor::Screen { x: px, y: py }, 10.0, ui::INK);
                n.pivot = (0.5, 0.5);
                out.texts.push(n);
            } else {
                ui::shape(
                    out,
                    ShapeKind::Diamond,
                    px,
                    py,
                    4.0,
                    ui::alpha(ui::GOLD, 0.8),
                );
            }
        }
    }

    let map = world.resource::<SharedMap>();
    // 가게·회사 같은 곳: 미니맵에서는 멀면 가장자리에 붙인다
    let mut labels: Vec<(f32, f32, &str)> = Vec::new();
    for (p, color, name, keep) in places(map) {
        let (mut x, mut y) = view.to_screen(p.x, p.z);
        let mut edge = false;
        if !view.contains(x, y, 6.0) {
            if big || !keep {
                continue;
            }
            let (dx, dy) = (x - view.x, y - view.y);
            let d = (dx * dx + dy * dy).sqrt().max(1e-3);
            if d * MINI_SCALE > 260.0 {
                continue;
            }
            let r = RADIUS - 7.0;
            x = view.x + dx / d * r;
            y = view.y + dy / d * r;
            edge = true;
        }
        if keep {
            let r = if big { 10.0 } else { 7.5 };
            badge(
                out,
                x,
                y,
                r,
                color,
                Some(place_icon(color)),
                if edge { 0.75 } else { 1.0 },
            );
        } else {
            // 도시 길가 가게: 작은 점 (지도가 그림표투성이가 되지 않게)
            ui::shape(out, ShapeKind::Dot, x, y, 3.0, [0.05, 0.05, 0.08, 0.8]);
            ui::shape(out, ShapeKind::Dot, x, y, 2.0, ui::alpha(color, 0.85));
        }
        if big && keep {
            labels.push((x, y, name));
        }
    }
    // 이름표: 겹치면 옮겨 보고, 그래도 겹치면 뺀다
    let mut taken: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (x, y, name) in labels {
        let lw = ui::text_width(name, 12.0) + 14.0;
        let lh = 20.0;
        let tries = [
            (x + 14.0, y - lh / 2.0),
            (x - lw / 2.0, y + 13.0),
            (x - lw / 2.0, y - lh - 13.0),
            (x - lw - 14.0, y - lh / 2.0),
        ];
        let free = |r: &(f32, f32, f32, f32)| {
            !taken
                .iter()
                .any(|t| r.0 < t.0 + t.2 && t.0 < r.0 + r.2 && r.1 < t.1 + t.3 && t.1 < r.1 + r.3)
        };
        let Some(&(lx, ly)) = tries.iter().find(|(lx, ly)| free(&(*lx, *ly, lw, lh))) else {
            continue;
        };
        taken.push((lx, ly, lw, lh));
        out.panels
            .push(Panel::new(lx, ly, lw, lh, ui::alpha(ui::INK, 0.82)).round(4.0));
        ui::label_at(
            out,
            name,
            lx + lw / 2.0,
            ly + lh / 2.0,
            12.0,
            ui::CREAM,
            (0.5, 0.5),
        );
    }
    // 다른 사람
    for (e, t, _) in world.query2::<Transform, CharacterLook>() {
        if world.has::<LocalPlayer>(e)
            || world.get::<InZone>(e).copied().unwrap_or_default().0 != OUTDOOR
        {
            continue;
        }
        let (x, y) = view.to_screen(t.position.x, t.position.z);
        if view.contains(x, y, 3.0) {
            ui::shape(out, ShapeKind::Dot, x, y, 3.6, [0.02, 0.05, 0.12, 0.9]);
            ui::shape(out, ShapeKind::Dot, x, y, 2.6, PEOPLE);
        }
    }
    // 가야 할 곳: 금빛 마름모 (미니맵에서 멀면 가장자리에)
    if let Some((OUTDOOR, p)) = crate::guide::goal(world).and_then(|g| g.target) {
        let (mut x, mut y) = view.to_screen(p.x, p.z);
        if !big && !view.contains(x, y, 8.0) {
            let (dx, dy) = (x - view.x, y - view.y);
            let d = (dx * dx + dy * dy).sqrt().max(1e-3);
            x = view.x + dx / d * (RADIUS - 8.0);
            y = view.y + dy / d * (RADIUS - 8.0);
        }
        ui::shape(out, ShapeKind::Diamond, x, y, 9.5, [0.05, 0.04, 0.02, 0.95]);
        ui::shape(out, ShapeKind::Diamond, x, y, 7.0, [1.0, 0.78, 0.2, 1.0]);
    }
    // 나: 보는 쪽 부채꼴 대신 옅은 원 + 화살표
    let (x, y) = view.to_screen(me.position.x, me.position.z);
    ui::shape(
        out,
        ShapeKind::Dot,
        x,
        y,
        if big { 15.0 } else { 12.0 },
        [1.0, 0.95, 0.8, 0.18],
    );
    let ahead = me.position + Vec3::new(me.yaw.sin(), 0.0, me.yaw.cos());
    let (ax, ay) = view.to_screen(ahead.x, ahead.z);
    let arrow = |size: f32, color: Rgba| Shape {
        kind: ShapeKind::Arrow,
        x,
        y,
        size,
        direction: (ax - x, ay - y),
        color,
    };
    out.shapes.push(arrow(10.0, [0.0, 0.0, 0.0, 0.75]));
    out.shapes.push(arrow(7.5, [1.0, 0.92, 0.7, 1.0]));

    if big {
        // 동네 이름: 크고 옅게
        let districts = [
            (District::Downtown, 0.0, -300.0),
            (District::Market, 110.0, 110.0),
            (District::Residential, 300.0, 230.0),
            (District::Park, city::LAKE_CENTER.x, -190.0),
            (District::Beach, 0.0, 418.0),
            (District::Village, 0.0, -50.0),
        ];
        for (d, wx, wz) in districts {
            let (x, y) = view.to_screen(wx, wz);
            let mut label = Text::new(
                d.name(),
                Anchor::Screen { x, y },
                18.0,
                [1.0, 0.98, 0.92, 0.85],
            );
            label.pivot = (0.5, 0.5);
            label.outline = Some([0.12, 0.14, 0.1, 0.5]);
            out.texts.push(label);
        }
        // 오른쪽 범례
        let lx = view.x + view.half_w + 36.0;
        let mut ly = view.y - view.half_h + 6.0;
        ui::label(out, "표시", lx, ly, 15.0, ui::GOLD);
        ui::ornament(
            out,
            lx,
            ly + 28.0,
            LEGEND_W - 50.0,
            ui::alpha(ui::GOLD, 0.4),
        );
        ly += 46.0;
        let rows: [(Rgba, Option<Icon>, &str); 5] = [
            (ME, None, "나"),
            (PEOPLE, None, "다른 사람"),
            (OFFICE, Some(Icon::Office), "회사"),
            (SHOP, Some(Icon::Shop), "가게"),
            (FIELD_DOT, Some(Icon::Ball), "운동장"),
        ];
        for (i, (color, icon, name)) in rows.iter().enumerate() {
            let cy = ly + 12.0;
            if i == 0 {
                out.shapes.push(Shape {
                    kind: ShapeKind::Arrow,
                    x: lx + 11.0,
                    y: cy,
                    size: 8.0,
                    direction: (0.0, -1.0),
                    color: [1.0, 0.92, 0.7, 1.0],
                });
            } else if icon.is_none() {
                ui::shape(out, ShapeKind::Dot, lx + 11.0, cy, 4.0, *color);
            } else {
                badge(out, lx + 11.0, cy, 10.0, *color, *icon, 1.0);
            }
            ui::label_at(out, *name, lx + 32.0, cy, 15.0, ui::CREAM, (0.0, 0.5));
            ly += 34.0;
        }
        // 축척
        ly += 16.0;
        let bar = 100.0 / view.meters_per_px;
        out.panels
            .push(Panel::new(lx, ly + 8.0, bar, 3.0, ui::CREAM));
        ui::label_at(
            out,
            "100 m",
            lx + bar + 10.0,
            ly + 9.0,
            12.0,
            ui::DIM,
            (0.0, 0.5),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_image_shows_streets_water_and_buildings() {
        let map = WorldMap::build();
        let img = image(&map);
        assert_eq!(img.len(), (MAP_SIZE * MAP_SIZE * 4) as usize);
        let at = |x: f32, z: f32| {
            let i = Canvas::to_px(x) as usize;
            let j = Canvas::to_px(z) as usize;
            let k = (j * MAP_SIZE as usize + i) * 4;
            [img[k], img[k + 1], img[k + 2]]
        };
        let s = map.streets[0].center();
        assert_eq!(at(s.x, s.z), STREET);
        assert_eq!(at(city::LAKE_CENTER.x, city::LAKE_CENTER.z), WATER);
        assert_eq!(at(0.0, 480.0), SEA);
        assert_eq!(at(0.0, 30.0), PATH, "마을 남북 길");
        let b = map
            .buildings
            .iter()
            .find(|b| b.kind == BuildingKind::Tower)
            .unwrap();
        let c = b.footprint.center();
        assert_eq!(at(c.x, c.z), building_color(BuildingKind::Tower));
    }

    #[test]
    fn map_view_round_trips() {
        let view = MapView {
            x: 100.0,
            y: 100.0,
            half_w: 90.0,
            half_h: 90.0,
            round: true,
            world: (10.0, 20.0),
            meters_per_px: 1.5,
            yaw: 0.7,
            map_half: WORLD_HALF,
            alpha: 1.0,
        };
        // 카메라가 보는 쪽(앞)이 화면 위
        let mut camera = OrbitCamera::new();
        camera.yaw = 0.7;
        let f = camera.forward();
        let (x, y) = view.to_screen(10.0 + f.x * 30.0, 20.0 + f.z * 30.0);
        assert!((x - 100.0).abs() < 1e-3 && y < 100.0, "({x}, {y})");
    }
}
