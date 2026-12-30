//! 월드 지도: 구역(바깥 마을, 건물 실내), 건물, 길, 가구, 문.
//! 서버와 클라이언트가 똑같이 만들어서 서버는 충돌·문 판정에, 클라이언트는 예측과 화면에 쓴다.
//!
//! 구역마다 좌표 공간이 따로 있다. 실내는 바깥과 좌표가 겹쳐도 서로 보이지 않고 부딪히지 않는다.
//! 문(트리거 영역)에 들어가면 연결된 구역의 정해진 자리로 옮겨진다.

use std::sync::Arc;

use terrive_math::Vec3;

use crate::WORLD_HALF;
use crate::worldgen::{self, Prop};

pub type ZoneId = u16;
pub const OUTDOOR: ZoneId = 0;
pub const OFFICE: ZoneId = 1;
/// 집 실내 틀. 실제 집은 사람마다 따로 있고(HOME_BASE부터), 모두 이 틀을 쓴다.
pub const HOME: ZoneId = 2;
/// 사람마다 있는 집 구역 번호의 시작
pub const HOME_BASE: ZoneId = 1000;

/// 이 구역이 누군가의 집인지
pub fn is_home(zone: ZoneId) -> bool {
    zone >= HOME_BASE
}

/// 계정 번호 → 그 사람 집의 구역 번호
pub fn home_zone_of(account: u64) -> ZoneId {
    HOME_BASE + (account % (ZoneId::MAX - HOME_BASE) as u64) as ZoneId
}

/// 화면·충돌에 쓰는 틀 구역 (집이면 HOME, 아니면 그대로)
pub fn template_of(zone: ZoneId) -> ZoneId {
    if is_home(zone) { HOME } else { zone }
}

/// 집 입구(주택 문 앞)와 집 안 출구에서 이 거리 안이면 드나들 수 있다
pub const HOME_DOOR_REACH: f32 = 2.5;

/// 서버·클라이언트가 공유하는 지도 (변하지 않으므로 Arc로 나눠 쓴다)
pub type SharedMap = Arc<WorldMap>;

/// 수평면의 축 정렬 사각형 (x, z)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub min_x: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_z: f32,
}

impl Rect {
    pub const fn new(min_x: f32, min_z: f32, max_x: f32, max_z: f32) -> Self {
        Self {
            min_x,
            min_z,
            max_x,
            max_z,
        }
    }

    /// 중심과 가로·세로 크기로
    pub fn centered(x: f32, z: f32, width: f32, depth: f32) -> Self {
        Self::new(
            x - width / 2.0,
            z - depth / 2.0,
            x + width / 2.0,
            z + depth / 2.0,
        )
    }

    pub fn contains(&self, x: f32, z: f32) -> bool {
        x >= self.min_x && x <= self.max_x && z >= self.min_z && z <= self.max_z
    }

    /// 가장 가까운 안쪽 점
    pub fn clamp(&self, x: f32, z: f32) -> (f32, f32) {
        (
            x.clamp(self.min_x, self.max_x),
            z.clamp(self.min_z, self.max_z),
        )
    }

    pub fn grow(&self, m: f32) -> Self {
        Self::new(
            self.min_x - m,
            self.min_z - m,
            self.max_x + m,
            self.max_z + m,
        )
    }

    pub fn center(&self) -> Vec3 {
        Vec3::new(
            (self.min_x + self.max_x) / 2.0,
            0.0,
            (self.min_z + self.max_z) / 2.0,
        )
    }

    pub fn width(&self) -> f32 {
        self.max_x - self.min_x
    }

    pub fn depth(&self) -> f32 {
        self.max_z - self.min_z
    }
}

/// 윗면 모양: 평평하거나, 용마루가 동서로 난 박공지붕
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Roof {
    Flat(f32),
    /// 처마 높이, 용마루까지 더 오르는 높이, 용마루의 z
    Gable {
        eave: f32,
        rise: f32,
        ridge_z: f32,
    },
}

/// 높이가 있는 장애물: 위에 설 수 있고, 뛰어넘거나 (벽이면) 기어오를 수 있다
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Solid {
    pub rect: Rect,
    pub roof: Roof,
    /// 벽을 타고 오를 수 있다 (건물·가판대)
    pub climbable: bool,
}

impl Solid {
    pub fn flat(rect: Rect, top: f32, climbable: bool) -> Self {
        Self {
            rect,
            roof: Roof::Flat(top),
            climbable,
        }
    }

    /// (x, z) 위 윗면 높이 (사각형 밖이면 가장 가까운 가장자리의 높이)
    pub fn top_at(&self, _x: f32, z: f32) -> f32 {
        match self.roof {
            Roof::Flat(top) => top,
            Roof::Gable {
                eave,
                rise,
                ridge_z,
            } => {
                let z = z.clamp(self.rect.min_z, self.rect.max_z);
                let half = (self.rect.depth() / 2.0).max(0.01);
                eave + rise * (1.0 - ((z - ridge_z).abs() / half).min(1.0))
            }
        }
    }

    /// 가장 높은 곳
    pub fn peak(&self) -> f32 {
        match self.roof {
            Roof::Flat(top) => top,
            Roof::Gable { eave, rise, .. } => eave + rise,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoneKind {
    Outdoor,
    Indoor,
}

/// 문: 트리거 영역에 들어가면 다른 구역으로 옮겨진다
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Door {
    pub trigger: Rect,
    pub to_zone: ZoneId,
    pub to_position: Vec3,
    pub to_yaw: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZoneDef {
    pub id: ZoneId,
    pub name: &'static str,
    pub kind: ZoneKind,
    /// 움직일 수 있는 범위 (원점 기준 ±x, ±z)
    pub half_x: f32,
    pub half_z: f32,
    /// 원기둥 장애물 (중심, 반지름)
    pub circles: Vec<(Vec3, f32)>,
    /// 상자 장애물 (높이 끝없음: 넘거나 오를 수 없다)
    pub boxes: Vec<Rect>,
    /// 높이가 있는 장애물 (건물·울타리·차·벤치...)
    pub solids: Vec<Solid>,
    pub doors: Vec<Door>,
    /// 장애물을 자리로 찾는 격자 (index()로 만든다. 장애물이 바뀌면 다시 만들어야 쓰인다)
    pub grid: ObstacleGrid,
}

/// 가까운 장애물만 골라 보는 격자: 칸마다 걸친 장애물 번호.
/// 이동 한 틱에 도시 전체(수천 개) 대신 몸 둘레 몇 칸만 본다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObstacleGrid {
    cell: f32,
    half: f32,
    n: i32,
    cells: Vec<Vec<u32>>,
    /// 만들 때의 (원, 상자, 높이 있는 것) 수: 다르면 낡은 격자라 쓰지 않는다
    built_for: (usize, usize, usize),
}

/// 번호의 위 2비트가 종류
const KIND_SHIFT: u32 = 30;
const KIND_CIRCLE: u32 = 0;
const KIND_BOX: u32 = 1;
const KIND_SOLID: u32 = 2;
const GRID_CELL: f32 = 8.0;

/// 몸 둘레의 장애물 (index가 없거나 낡았으면 전부)
#[derive(Debug, Clone, Default)]
pub struct Nearby {
    pub circles: Vec<(Vec3, f32)>,
    pub boxes: Vec<Rect>,
    pub solids: Vec<Solid>,
    picks: Vec<u32>,
}

impl ObstacleGrid {
    fn cell_range(&self, r: &Rect) -> (i32, i32, i32, i32) {
        let to = |v: f32| (((v + self.half) / self.cell).floor() as i32).clamp(0, self.n - 1);
        (to(r.min_x), to(r.min_z), to(r.max_x), to(r.max_z))
    }
}

impl ZoneDef {
    /// 장애물 격자를 만든다 (장애물을 다 넣은 뒤에)
    pub fn index(&mut self) {
        let half = self.half_x.max(self.half_z) + GRID_CELL;
        let n = ((half * 2.0 / GRID_CELL).ceil() as i32).max(1);
        let mut grid = ObstacleGrid {
            cell: GRID_CELL,
            half,
            n,
            cells: vec![Vec::new(); (n * n) as usize],
            built_for: (self.circles.len(), self.boxes.len(), self.solids.len()),
        };
        let mut put = |r: Rect, id: u32| {
            let (x0, z0, x1, z1) = grid.cell_range(&r);
            for j in z0..=z1 {
                for i in x0..=x1 {
                    grid.cells[(j * n + i) as usize].push(id);
                }
            }
        };
        for (k, (c, r)) in self.circles.iter().enumerate() {
            put(
                Rect::centered(c.x, c.z, r * 2.0, r * 2.0),
                k as u32 | KIND_CIRCLE << KIND_SHIFT,
            );
        }
        for (k, b) in self.boxes.iter().enumerate() {
            put(*b, k as u32 | KIND_BOX << KIND_SHIFT);
        }
        for (k, s) in self.solids.iter().enumerate() {
            put(s.rect, k as u32 | KIND_SOLID << KIND_SHIFT);
        }
        self.grid = grid;
    }

    /// (x, z)에서 reach 안에 걸칠 수 있는 장애물을 out에 담는다
    pub fn nearby(&self, p: Vec3, reach: f32, out: &mut Nearby) {
        out.circles.clear();
        out.boxes.clear();
        out.solids.clear();
        let g = &self.grid;
        if g.cells.is_empty()
            || g.built_for != (self.circles.len(), self.boxes.len(), self.solids.len())
        {
            out.circles.extend_from_slice(&self.circles);
            out.boxes.extend_from_slice(&self.boxes);
            out.solids.extend_from_slice(&self.solids);
            return;
        }
        out.picks.clear();
        let (x0, z0, x1, z1) = g.cell_range(&Rect::centered(p.x, p.z, reach * 2.0, reach * 2.0));
        for j in z0..=z1 {
            for i in x0..=x1 {
                out.picks
                    .extend_from_slice(&g.cells[(j * g.n + i) as usize]);
            }
        }
        // 여러 칸에 걸친 것은 한 번만 (순서도 늘 같게: 서버·클라이언트 결과가 같아야 한다)
        out.picks.sort_unstable();
        out.picks.dedup();
        for &id in &out.picks {
            let k = (id & ((1 << KIND_SHIFT) - 1)) as usize;
            match id >> KIND_SHIFT {
                KIND_CIRCLE => out.circles.push(self.circles[k]),
                KIND_BOX => out.boxes.push(self.boxes[k]),
                _ => out.solids.push(self.solids[k]),
            }
        }
    }

    /// 땅에서 지나갈 수 없는 모든 사각형 (상자 + 높이 있는 장애물)
    pub fn blockers(&self) -> impl Iterator<Item = &Rect> {
        self.boxes.iter().chain(self.solids.iter().map(|s| &s.rect))
    }

    pub fn empty(id: ZoneId, kind: ZoneKind, half_x: f32, half_z: f32) -> Self {
        Self {
            id,
            name: "",
            kind,
            half_x,
            half_z,
            circles: Vec::new(),
            boxes: Vec::new(),
            solids: Vec::new(),
            doors: Vec::new(),
            grid: ObstacleGrid::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuildingKind {
    Office,
    /// 도시 빌딩 (들어갈 수 없다, 유리 창이 줄지은 벽)
    Tower,
    House,
    Shop,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Building {
    pub kind: BuildingKind,
    pub footprint: Rect,
    pub height: f32,
    /// 문이 있는 면: +1이면 남쪽(+z) 벽, -1이면 북쪽(-z) 벽
    pub door_side: f32,
    /// 문의 x 위치
    pub door_x: f32,
    /// 색 번호 (클라이언트 팔레트)
    pub color: u8,
    /// 들어갈 수 있는 실내 구역
    pub interior: Option<ZoneId>,
    /// 문 위 간판
    pub sign: Option<&'static str>,
}

/// 울타리 한 줄: 땅 위의 두 끝점 (동서 또는 남북으로 곧게)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fence {
    pub from: Vec3,
    pub to: Vec3,
}

/// 울타리 충돌 두께
pub const FENCE_THICKNESS: f32 = 0.25;
/// 울타리 높이 (뛰어넘을 수 있다)
pub const FENCE_HEIGHT: f32 = 0.95;
/// 가판대 지붕 높이
pub const STALL_HEIGHT: f32 = 2.5;
/// 뒷마당 깊이 (집 뒷벽에서)
pub const YARD_DEPTH: f32 = 3.5;

impl Fence {
    pub fn collider(&self) -> Rect {
        let h = FENCE_THICKNESS / 2.0;
        Rect::new(
            self.from.x.min(self.to.x) - h,
            self.from.z.min(self.to.z) - h,
            self.from.x.max(self.to.x) + h,
            self.from.z.max(self.to.z) + h,
        )
    }

    pub fn length(&self) -> f32 {
        horizontal_distance(self.from, self.to)
    }
}

impl Building {
    /// 몸이 부딪히고 올라설 수 있는 덩어리: 회사·빌딩은 평평한 옥상(난간 띠 위), 집·가게는 박공지붕
    pub fn solid(&self) -> Solid {
        let f = self.footprint;
        let roof = match self.kind {
            BuildingKind::Office | BuildingKind::Tower => Roof::Flat(self.height + 0.4),
            BuildingKind::House | BuildingKind::Shop => Roof::Gable {
                eave: self.height,
                rise: (f.depth() * 0.36).clamp(2.0, 3.0),
                ridge_z: f.center().z,
            },
        };
        Solid {
            rect: f,
            roof,
            climbable: true,
        }
    }

    /// 뒷마당 땅 (집만)
    pub fn yard(&self) -> Option<Rect> {
        if self.kind != BuildingKind::House {
            return None;
        }
        let f = self.footprint;
        let (x0, x1) = (f.min_x + 0.3, f.max_x - 0.3);
        Some(if self.door_side > 0.0 {
            Rect::new(x0, f.min_z - YARD_DEPTH, x1, f.min_z)
        } else {
            Rect::new(x0, f.max_z, x1, f.max_z + YARD_DEPTH)
        })
    }

    /// 뒷마당을 두르는 울타리 세 줄 (옆 둘, 뒤 하나)
    pub fn yard_fences(&self) -> Vec<Fence> {
        let Some(y) = self.yard() else {
            return Vec::new();
        };
        let (wall, back) = if self.door_side > 0.0 {
            (y.max_z, y.min_z)
        } else {
            (y.min_z, y.max_z)
        };
        let p = |x: f32, z: f32| Vec3::new(x, 0.0, z);
        vec![
            Fence {
                from: p(y.min_x, wall),
                to: p(y.min_x, back),
            },
            Fence {
                from: p(y.min_x, back),
                to: p(y.max_x, back),
            },
            Fence {
                from: p(y.max_x, back),
                to: p(y.max_x, wall),
            },
        ]
    }

    /// 문이 있는 벽의 z
    pub fn door_z(&self) -> f32 {
        if self.door_side > 0.0 {
            self.footprint.max_z
        } else {
            self.footprint.min_z
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FurnitureKind {
    Desk,
    Chair,
    Plant,
    MeetingTable,
    Counter,
    Sofa,
    // 집 꾸미기용
    Table,
    Rug,
    Lamp,
    Bookshelf,
    Bed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Furniture {
    pub zone: ZoneId,
    pub kind: FurnitureKind,
    pub position: Vec3,
    pub yaw: f32,
    /// 바닥 크기 (가로 x, 세로 z). 장애물 판정에도 쓴다.
    pub width: f32,
    pub depth: f32,
}

impl Furniture {
    pub(crate) fn blocks(&self) -> bool {
        !matches!(self.kind, FurnitureKind::Chair | FurnitureKind::Rug)
    }
}

/// 자리 종류: 일하는 자리인지 쉬는 자리인지
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatKind {
    Desk,
    Meeting,
    Lounge,
}

impl SeatKind {
    /// 근무 시간에 앉아 있으면 일한 것으로 치는 자리
    pub fn is_work(self) -> bool {
        matches!(self, SeatKind::Desk | SeatKind::Meeting)
    }
}

/// 앉을 수 있는 자리 (의자, 소파)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    pub zone: ZoneId,
    pub kind: SeatKind,
    /// 앉았을 때 발 위치 (바닥 높이)
    pub position: Vec3,
    /// 앉아서 바라보는 방향
    pub yaw: f32,
}

pub use crate::shops::Shop;

/// 낚시터 매점 가판대 (연못 북서쪽 둑)
pub const FISHING_STALL: Vec3 = Vec3::new(
    crate::play::POND_CENTER.x - crate::play::POND_RADIUS - 2.0,
    0.0,
    crate::play::POND_CENTER.z - crate::play::POND_RADIUS + 1.0,
);

/// 가로등 (길가). 밤이면 불이 켜진다.
pub const STREET_LAMPS: [Vec3; 8] = [
    Vec3::new(3.6, 0.0, 14.0),
    Vec3::new(-3.6, 0.0, 26.0),
    Vec3::new(-3.6, 0.0, -14.0),
    Vec3::new(3.6, 0.0, -20.0),
    Vec3::new(-12.0, 0.0, 3.2),
    Vec3::new(12.0, 0.0, -3.2),
    Vec3::new(-30.0, 0.0, -3.2),
    Vec3::new(30.0, 0.0, 3.2),
];
/// 가로등 기둥 굵기 (반지름)
pub const STREET_LAMP_RADIUS: f32 = 0.18;

/// 씨앗 가게 가판대 (광장 서북쪽, 동서 길 옆)
pub const SEED_STALL: Vec3 = Vec3::new(-8.0, 0.0, 7.5);

/// 이 거리(m) 안에서만 가게를 쓸 수 있다
pub const SHOP_REACH: f32 = 2.5;

/// 이 거리(m) 안에 있는 자리에만 앉을 수 있다
pub const SEAT_REACH: f32 = 2.0;
/// 앉는 면 높이 (m)
pub const SEAT_HEIGHT: f32 = 0.45;

#[derive(Debug, Clone, PartialEq)]
pub struct WorldMap {
    pub zones: Vec<ZoneDef>,
    /// 집 뒷마당 울타리 (지나갈 수 없다)
    pub fences: Vec<Fence>,
    pub props: Vec<Prop>,
    pub buildings: Vec<Building>,
    /// 마을 돌길
    pub roads: Vec<Rect>,
    /// 도시 차도 (양옆에 보도가 `city::SIDEWALK`만큼)
    pub streets: Vec<Rect>,
    /// 가로등 (마을 + 도시)
    pub lamps: Vec<Vec3>,
    /// 길가 물건 (벤치, 쓰레기통, 세워 둔 차)
    pub street_items: Vec<crate::city::StreetItem>,
    pub furniture: Vec<Furniture>,
    pub seats: Vec<Seat>,
    pub shops: Vec<Shop>,
    /// 집 입구: 주택 문 앞 (바깥)
    pub house_entrances: Vec<Vec3>,
    /// 집 안에서 나가는 곳 (HOME 틀 좌표)
    pub home_exit: Vec3,
    /// 집에 들어오면 서는 곳 (HOME 틀 좌표)
    pub home_arrival: Vec3,
}

pub fn horizontal_distance(a: Vec3, b: Vec3) -> f32 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

/// 가구 기준 좌표(local)를 월드 좌표로 (yaw만큼 Y축 회전)
fn rotate_local(origin: Vec3, yaw: f32, x: f32, z: f32) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    Vec3::new(origin.x + x * c + z * s, origin.y, origin.z - x * s + z * c)
}

pub(crate) fn seats_of(furniture: &[Furniture]) -> Vec<Seat> {
    let mut seats = Vec::new();
    // 회의 탁자 가까이 있는 의자는 회의 자리
    let near_meeting_table = |f: &Furniture| {
        furniture.iter().any(|t| {
            t.kind == FurnitureKind::MeetingTable
                && t.zone == f.zone
                && horizontal_distance(t.position, f.position) < 2.5
        })
    };
    for f in furniture {
        let (kind, locals): (SeatKind, &[(f32, f32)]) = match f.kind {
            // 가게에서는 쉬는 자리
            FurnitureKind::Chair if crate::shops::is_shop(f.zone) => {
                (SeatKind::Lounge, &[(0.0, 0.0)])
            }
            FurnitureKind::Chair if near_meeting_table(f) => (SeatKind::Meeting, &[(0.0, 0.0)]),
            FurnitureKind::Chair => (SeatKind::Desk, &[(0.0, 0.0)]),
            FurnitureKind::Sofa => (SeatKind::Lounge, &[(-0.8, 0.1), (0.8, 0.1)]),
            _ => continue,
        };
        for &(x, z) in locals {
            seats.push(Seat {
                zone: f.zone,
                kind,
                position: rotate_local(f.position, f.yaw, x, z),
                yaw: f.yaw,
            });
        }
    }
    seats
}

/// 집 실내 크기 (원점 기준 ±)
pub const HOME_HALF_X: f32 = 6.0;
pub const HOME_HALF_Z: f32 = 5.0;

/// 실내 벽 높이 (위에서 내려다보기 좋게 낮게 자른 벽)
pub const INTERIOR_WALL_HEIGHT: f32 = 1.1;
/// 문 트리거의 폭과 깊이
const DOOR_WIDTH: f32 = 2.4;
const DOOR_DEPTH: f32 = 0.8;
/// 가게와 집의 문은 폭이 좁고 얕다: 벽을 따라 지나가다 빨려 들어가지 않게
const SMALL_DOOR_WIDTH: f32 = 1.5;
const SMALL_DOOR_DEPTH: f32 = 0.55;
/// 가게에서 나왔을 때 문에서 떨어져 서는 거리 (보도 안)
const SHOP_EXIT_DISTANCE: f32 = 1.5;
/// 문을 나왔을 때 서는 거리 (트리거에 다시 걸리지 않을 만큼)
const DOOR_EXIT_DISTANCE: f32 = 2.5;

/// 가게·집 문 앞의 닿는 자리
fn small_door(b: &Building) -> Rect {
    let (wall, s) = (b.door_z(), b.door_side);
    Rect::new(
        b.door_x - SMALL_DOOR_WIDTH / 2.0,
        wall.min(wall + s * SMALL_DOOR_DEPTH),
        b.door_x + SMALL_DOOR_WIDTH / 2.0,
        wall.max(wall + s * SMALL_DOOR_DEPTH),
    )
}

impl WorldMap {
    /// 구역 정의. 사람마다 있는 집은 HOME 틀을 돌려준다.
    pub fn zone(&self, id: ZoneId) -> Option<&ZoneDef> {
        let id = template_of(id);
        self.zones.iter().find(|z| z.id == id)
    }

    /// 이 위치에서 가장 가까운 집 입구 (바깥, 닿는 거리 안)
    pub fn nearest_house_entrance(&self, zone: ZoneId, position: Vec3) -> Option<usize> {
        if zone != OUTDOOR {
            return None;
        }
        self.house_entrances
            .iter()
            .enumerate()
            .map(|(i, p)| (i, horizontal_distance(*p, position)))
            .filter(|(_, d)| *d <= HOME_DOOR_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// 주택 문에 닿았는지 (걸어 들어가면 내 집으로)
    pub fn at_house_door(&self, zone: ZoneId, position: Vec3) -> bool {
        zone == OUTDOOR
            && position.y < 1.0
            && self
                .buildings
                .iter()
                .filter(|b| b.kind == BuildingKind::House)
                .any(|b| small_door(b).contains(position.x, position.z))
    }

    /// 집 안 문에 닿았는지 (걸어 나가면 바깥으로)
    pub fn at_home_exit(&self, zone: ZoneId, position: Vec3) -> bool {
        is_home(zone) && (position.x).abs() < 1.1 && position.z > HOME_HALF_Z - 0.8
    }

    /// 문을 막 지나온 사람이 등질 문의 반대쪽 방향. 실내 문은 모두 남쪽 벽에 있고,
    /// 바깥에서는 가장 가까운 건물 문을 등진다 (가까운 문이 없으면 None)
    pub fn away_from_door(&self, zone: ZoneId, position: Vec3) -> Option<f32> {
        if zone != OUTDOOR {
            return Some(std::f32::consts::PI);
        }
        let far =
            |b: &Building| horizontal_distance(Vec3::new(b.door_x, 0.0, b.door_z()), position);
        self.buildings
            .iter()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .filter(|b| far(b) < 6.0)
            .map(|b| {
                if b.door_side > 0.0 {
                    0.0
                } else {
                    std::f32::consts::PI
                }
            })
    }

    pub fn seat(&self, index: u16) -> Option<&Seat> {
        self.seats.get(index as usize)
    }

    pub fn shop(&self, index: u16) -> Option<&Shop> {
        self.shops.get(index as usize)
    }

    /// 이 위치에서 쓸 수 있는 가장 가까운 가게
    pub fn nearest_shop(&self, zone: ZoneId, position: Vec3) -> Option<u16> {
        self.shops
            .iter()
            .enumerate()
            .filter(|(_, s)| s.zone == zone)
            .map(|(i, s)| (i, horizontal_distance(s.position, position)))
            .filter(|(_, d)| *d <= SHOP_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i as u16)
    }

    /// 이 위치에서 앉을 수 있는 가장 가까운 자리
    pub fn nearest_seat(&self, zone: ZoneId, position: Vec3) -> Option<u16> {
        self.seats
            .iter()
            .enumerate()
            .filter(|(_, s)| s.zone == zone)
            .map(|(i, s)| (i, horizontal_distance(s.position, position)))
            .filter(|(_, d)| *d <= SEAT_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i as u16)
    }

    /// 실제 게임 지도
    pub fn build() -> Self {
        let roads = vec![
            // 남북 큰길: 회사 정문에서 남쪽 도시 큰길까지
            Rect::new(-3.0, -24.0, 3.0, 58.0),
            // 동서 길: 양쪽 도시 큰길까지
            Rect::new(-58.0, -2.5, 58.0, 2.5),
        ];
        let city = crate::city::build();
        let streets = city.streets.clone();
        let lamps: Vec<Vec3> = STREET_LAMPS
            .iter()
            .copied()
            .chain(city.lamps.iter().copied())
            .collect();
        let mut buildings = vec![
            Building {
                kind: BuildingKind::Office,
                footprint: Rect::new(-11.0, -38.0, 11.0, -24.0),
                height: 10.0,
                door_side: 1.0,
                door_x: 0.0,
                color: 0,
                interior: Some(OFFICE),
                sign: Some("테리브 오피스"),
            },
            Building {
                kind: BuildingKind::House,
                footprint: Rect::centered(-19.0, -10.0, 9.0, 7.0),
                height: 4.0,
                door_side: 1.0,
                door_x: -19.0,
                color: 1,
                interior: None,
                sign: None,
            },
            Building {
                kind: BuildingKind::House,
                footprint: Rect::centered(19.0, -10.0, 8.0, 7.0),
                height: 4.5,
                door_side: 1.0,
                door_x: 19.0,
                color: 2,
                interior: None,
                sign: None,
            },
            Building {
                kind: BuildingKind::Shop,
                footprint: Rect::centered(-19.0, 10.0, 10.0, 7.0),
                height: 4.0,
                door_side: -1.0,
                door_x: -19.0,
                color: 3,
                interior: None,
                sign: Some("생활용품점"),
            },
            Building {
                kind: BuildingKind::House,
                footprint: Rect::centered(19.0, 10.0, 8.0, 7.0),
                height: 4.0,
                door_side: -1.0,
                door_x: 19.0,
                color: 4,
                interior: None,
                sign: None,
            },
        ];
        buildings.extend(city.buildings.iter().copied());
        // 가게와 빌딩마다 들어갈 수 있는 실내가 있다 (가게 번호가 먼저)
        let mut next = crate::shops::SHOP_BASE;
        for kind in [BuildingKind::Shop, BuildingKind::Tower] {
            for b in buildings.iter_mut().filter(|b| b.kind == kind) {
                b.interior = Some(next);
                b.sign = b.sign.or(Some(crate::shops::theme_of(b).name()));
                next += 1;
            }
        }

        // 나무·바위는 건물·길·연못·운동장·광장을 피해 놓는다
        let pond = crate::play::POND_CENTER;
        let pond_r = crate::play::POND_RADIUS + crate::play::FISH_REACH + 2.0;
        let keep_out: Vec<Rect> = buildings
            .iter()
            .map(|b| b.footprint.grow(3.0))
            .chain(buildings.iter().filter_map(|b| Some(b.yard()?.grow(2.6))))
            .chain(roads.iter().map(|r| r.grow(1.5)))
            .chain(streets.iter().map(|r| r.grow(crate::city::SIDEWALK + 0.8)))
            .chain([Rect::new(
                -WORLD_HALF,
                crate::city::SHORE_ROAD_Z - 8.0,
                WORLD_HALF,
                WORLD_HALF,
            )])
            .chain([
                Rect::new(
                    pond.x - pond_r - 3.0,
                    pond.z - pond_r,
                    pond.x + pond_r,
                    pond.z + pond_r,
                ),
                crate::play::FIELD.grow(3.0),
                Rect::centered(SEED_STALL.x, SEED_STALL.z, 6.0, 6.0),
            ])
            .chain(lamps.iter().map(|p| Rect::centered(p.x, p.z, 3.0, 3.0)))
            .collect();
        let lake = (crate::city::LAKE_CENTER, crate::city::LAKE_RADIUS);
        let mut props: Vec<Prop> = worldgen::generate(worldgen::WORLD_SEED)
            .into_iter()
            .chain(worldgen::park(
                worldgen::WORLD_SEED + 1,
                crate::city::PARK.grow(-6.0),
                lake,
                650,
            ))
            .filter(|p| {
                let (x, z) = (p.position.x, p.position.z);
                let in_lake = horizontal_distance(p.position, lake.0) < lake.1 + 6.0;
                let district = crate::city::district_at(x, z);
                !in_lake
                    && district != crate::city::District::Downtown
                    && !keep_out.iter().any(|r| r.contains(x, z))
            })
            .collect();
        // 큰길 가로수
        props.extend(city.street_trees.iter().enumerate().map(|(i, p)| Prop {
            kind: crate::worldgen::PropKind::RoundTree {
                leaf: (i % 3) as u8,
                blossom: i % 11 == 0,
            },
            position: *p,
            yaw: i as f32 * 1.7,
            size: 1.05 + (i % 4) as f32 * 0.08,
        }));

        let mut outdoor = ZoneDef::empty(OUTDOOR, ZoneKind::Outdoor, WORLD_HALF, WORLD_HALF);
        outdoor.name = "도시";
        outdoor.circles = props
            .iter()
            .filter_map(|p| Some((p.position, p.collider_radius()?)))
            .collect();
        outdoor.solids = buildings.iter().map(|b| b.solid()).collect();
        let fences: Vec<Fence> = buildings.iter().flat_map(|b| b.yard_fences()).collect();
        outdoor.solids.extend(
            fences
                .iter()
                .map(|f| Solid::flat(f.collider(), FENCE_HEIGHT, false)),
        );
        outdoor.solids.extend(
            city.street_items
                .iter()
                .map(|i| Solid::flat(i.collider(), i.height(), false)),
        );
        // 연못과 매점 가판대에는 들어갈 수 없다
        outdoor.circles.push((pond, crate::play::POND_RADIUS));
        outdoor
            .circles
            .extend(lamps.iter().map(|p| (*p, STREET_LAMP_RADIUS)));
        // 호수와 바다에는 들어갈 수 없다
        outdoor.circles.push(lake);
        outdoor.boxes.push(Rect::new(
            -WORLD_HALF,
            crate::city::SEA_Z,
            WORLD_HALF,
            WORLD_HALF,
        ));
        for stall in [FISHING_STALL, SEED_STALL] {
            outdoor.solids.push(Solid::flat(
                Rect::centered(stall.x, stall.z, 2.0, 1.2),
                STALL_HEIGHT,
                true,
            ));
        }

        // 가판대를 지키는 점원
        for stall in [FISHING_STALL, SEED_STALL] {
            outdoor.circles.push((stall + Vec3::Z * 0.95, 0.3));
        }

        let (mut office, mut furniture) = office_interior();
        office.name = "회사";
        let mut rooms = Vec::new();
        for b in &buildings {
            let Some(inside) = b.interior else { continue };
            let wall = b.door_z();
            let s = b.door_side;
            let office_door = Rect::new(
                b.door_x - DOOR_WIDTH / 2.0,
                wall.min(wall + s * DOOR_DEPTH),
                b.door_x + DOOR_WIDTH / 2.0,
                wall.max(wall + s * DOOR_DEPTH),
            );
            let mut room;
            let (interior, trigger, step) = if inside == OFFICE {
                (&mut office, office_door, DOOR_EXIT_DISTANCE)
            } else {
                let (zone, pieces) = crate::shops::interior(inside, crate::shops::Plan::of(b));
                furniture.extend(pieces);
                room = zone;
                if b.kind == BuildingKind::Tower {
                    (&mut room, office_door, DOOR_EXIT_DISTANCE)
                } else {
                    (&mut room, small_door(b), SHOP_EXIT_DISTANCE)
                }
            };
            // 바깥 → 안
            outdoor.doors.push(Door {
                trigger,
                to_zone: inside,
                to_position: Vec3::new(0.0, 0.0, interior.half_z - DOOR_EXIT_DISTANCE - 0.5),
                to_yaw: std::f32::consts::PI,
            });
            // 안 → 바깥 (실내 문은 남쪽 벽 가운데)
            let hz = interior.half_z;
            interior.doors.push(Door {
                trigger: Rect::new(
                    -DOOR_WIDTH / 2.0,
                    hz - DOOR_DEPTH - 0.4,
                    DOOR_WIDTH / 2.0,
                    hz,
                ),
                to_zone: OUTDOOR,
                to_position: Vec3::new(b.door_x, 0.0, wall + s * step),
                to_yaw: if s > 0.0 { 0.0 } else { std::f32::consts::PI },
            });
            if inside != OFFICE {
                let mut room = interior.clone();
                room.index();
                rooms.push(room);
            }
        }

        let seats = seats_of(&furniture);
        let shops = crate::shops::all(&buildings, &furniture);
        let house_entrances = buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::House)
            .map(|b| Vec3::new(b.door_x, 0.0, b.door_z() + b.door_side * 1.3))
            .collect();
        let mut home = ZoneDef::empty(HOME, ZoneKind::Indoor, HOME_HALF_X, HOME_HALF_Z);
        home.name = "집";
        // 서쪽 벽의 화분 (텃밭)
        home.boxes
            .extend((0..crate::garden::PLOTS).map(crate::garden::planter_box));
        for z in [&mut outdoor, &mut office, &mut home] {
            z.index();
        }
        Self {
            zones: [outdoor, office, home].into_iter().chain(rooms).collect(),
            fences,
            props,
            buildings,
            roads,
            streets,
            lamps,
            street_items: city.street_items.clone(),
            furniture,
            seats,
            shops,
            house_entrances,
            home_exit: Vec3::new(0.0, 0.0, HOME_HALF_Z - 0.8),
            home_arrival: Vec3::new(0.0, 0.0, HOME_HALF_Z - 2.2),
        }
    }

    pub fn shared() -> SharedMap {
        Arc::new(Self::build())
    }
}

/// 회사 사무실: 책상 12개, 회의 탁자, 안내 데스크, 소파, 화분
fn office_interior() -> (ZoneDef, Vec<Furniture>) {
    let mut zone = ZoneDef::empty(OFFICE, ZoneKind::Indoor, 12.0, 8.0);
    let mut furniture = Vec::new();
    let mut add = |kind, x: f32, z: f32, yaw: f32, width: f32, depth: f32| {
        furniture.push(Furniture {
            zone: OFFICE,
            kind,
            position: Vec3::new(x, 0.0, z),
            yaw,
            width,
            depth,
        });
    };
    // 가운데 통로를 두고 양쪽에 책상 줄 (의자는 책상 남쪽, 북쪽을 바라봄)
    for x in [-8.0, -4.5, 4.5, 8.0] {
        for z in [-3.5, -0.5, 2.5] {
            add(FurnitureKind::Desk, x, z, 0.0, 1.8, 0.9);
            add(
                FurnitureKind::Chair,
                x,
                z + 0.9,
                std::f32::consts::PI,
                0.6,
                0.6,
            );
        }
    }
    add(FurnitureKind::MeetingTable, 0.0, -5.8, 0.0, 4.0, 1.6);
    for x in [-1.2, 0.0, 1.2] {
        add(FurnitureKind::Chair, x, -7.0, 0.0, 0.6, 0.6);
    }
    add(FurnitureKind::Counter, -8.5, 6.2, 0.0, 3.0, 0.8);
    add(
        FurnitureKind::Sofa,
        8.5,
        6.6,
        std::f32::consts::PI,
        3.0,
        0.9,
    );
    for (x, z) in [(-11.2, -7.2), (11.2, -7.2), (-11.2, 4.5), (11.2, 4.5)] {
        add(FurnitureKind::Plant, x, z, 0.0, 0.7, 0.7);
    }
    zone.boxes = furniture
        .iter()
        .filter(|f| f.blocks())
        .map(|f| Rect::centered(f.position.x, f.position.z, f.width, f.depth))
        .collect();
    (zone, furniture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn office_has_seats_facing_their_tables() {
        let map = WorldMap::build();
        // 책상 의자 12 + 회의 의자 3 + 소파 2
        let office: Vec<Seat> = map
            .seats
            .iter()
            .filter(|s| s.zone == OFFICE)
            .copied()
            .collect();
        assert_eq!(office.len(), 17);
        // 가게 의자에 앉아도 일한 것으로 치지 않는다
        assert!(
            map.seats
                .iter()
                .filter(|s| s.zone != OFFICE)
                .all(|s| crate::shops::is_shop(s.zone) && s.kind == SeatKind::Lounge)
        );
        // 책상 의자는 북쪽(-z) 책상을 바라본다
        let first = map.seats[0];
        assert!((first.yaw - std::f32::consts::PI).abs() < 1e-6);
        let sofa = &office[15..];
        assert!(sofa.iter().all(|s| (s.position.z - 6.5).abs() < 1e-4));
        let count = |k| office.iter().filter(|s| s.kind == k).count();
        assert_eq!(
            (
                count(SeatKind::Desk),
                count(SeatKind::Meeting),
                count(SeatKind::Lounge)
            ),
            (12, 3, 2)
        );
        assert_eq!(map.nearest_seat(OUTDOOR, first.position), None);
        assert_eq!(map.nearest_seat(OFFICE, first.position), Some(0));
        assert_eq!(
            map.nearest_seat(OFFICE, Vec3::new(0.0, 0.0, 0.0)),
            None,
            "가운데 통로에서는 의자가 멀다"
        );
    }

    #[test]
    fn shops_are_reachable_and_sell_known_items() {
        let map = WorldMap::build();
        assert!(map.shops.len() >= 4);
        for (i, shop) in map.shops.iter().enumerate() {
            assert_eq!(map.nearest_shop(shop.zone, shop.position), Some(i as u16));
            assert!(
                shop.stock
                    .iter()
                    .chain(shop.buys)
                    .all(|(item, price)| crate::items::item(*item).is_some() && *price > 0)
            );
            assert!(shop.rows() <= 10, "창 하나에 다 보여야 한다");
            // 사 주는 값은 파는 값보다 싸다 (사고 되팔아 돈을 벌 수 없다)
            for (item, sell) in shop.buys {
                if let Some((_, buy)) = shop.stock.iter().find(|(i, _)| i == item) {
                    assert!(sell < buy);
                }
            }
            // 손님이 서는 곳은 걸어갈 수 있는 곳이어야 한다
            let zone = map.zone(shop.zone).unwrap();
            assert!(
                !zone
                    .blockers()
                    .any(|b| b.grow(0.3).contains(shop.position.x, shop.position.z)),
                "{} 앞이 막혀 있음",
                shop.name
            );
        }
    }

    #[test]
    fn deterministic() {
        assert_eq!(WorldMap::build(), WorldMap::build());
    }

    #[test]
    fn nothing_grows_on_roads_or_buildings() {
        let map = WorldMap::build();
        for p in &map.props {
            for b in &map.buildings {
                assert!(!b.footprint.contains(p.position.x, p.position.z));
            }
            for r in &map.roads {
                assert!(!r.contains(p.position.x, p.position.z));
            }
        }
    }

    #[test]
    fn street_lamps_stand_beside_roads_in_the_open() {
        let map = WorldMap::build();
        let zone = map.zone(OUTDOOR).unwrap();
        for p in STREET_LAMPS {
            assert!(
                !map.roads.iter().any(|r| r.contains(p.x, p.z)),
                "길 위: {p:?}"
            );
            assert!(
                map.roads.iter().any(|r| r.grow(1.5).contains(p.x, p.z)),
                "길가가 아님: {p:?}"
            );
            assert!(
                !zone.blockers().any(|b| b.grow(1.0).contains(p.x, p.z)),
                "{p:?}"
            );
            for d in &zone.doors {
                assert!(horizontal_distance(d.to_position, p) > 2.0, "문 앞: {p:?}");
            }
        }
    }

    #[test]
    fn arrivals_face_away_from_the_door() {
        let map = WorldMap::build();
        let mut seen = 0;
        for zone in &map.zones {
            for d in &zone.doors {
                assert_eq!(
                    map.away_from_door(d.to_zone, d.to_position),
                    Some(d.to_yaw),
                    "{:?} -> {:?}",
                    zone.id,
                    d.to_zone
                );
                seen += 1;
            }
        }
        assert!(seen > 10);
        // 집에서 나오면 집을 등진다
        for e in &map.house_entrances {
            let house = map
                .buildings
                .iter()
                .filter(|b| b.kind == BuildingKind::House)
                .min_by(|a, b| {
                    let d = |b: &Building| {
                        horizontal_distance(Vec3::new(b.door_x, 0.0, b.door_z()), *e)
                    };
                    d(a).total_cmp(&d(b))
                })
                .unwrap();
            let yaw = map.away_from_door(OUTDOOR, *e).expect("문 앞이다");
            assert!(yaw.cos() * house.door_side > 0.9, "{e:?}");
        }
        assert_eq!(
            map.away_from_door(crate::map::HOME, map.home_arrival),
            Some(std::f32::consts::PI)
        );
    }

    #[test]
    fn doors_lead_to_existing_zones_outside_their_triggers() {
        let map = WorldMap::build();
        for zone in &map.zones {
            for d in &zone.doors {
                let target = map.zone(d.to_zone).expect("문이 없는 구역으로 이어짐");
                assert!(d.to_position.x.abs() < target.half_x);
                assert!(d.to_position.z.abs() < target.half_z);
                for back in &target.doors {
                    assert!(
                        !back.trigger.contains(d.to_position.x, d.to_position.z),
                        "도착하자마자 다시 문에 걸림"
                    );
                }
            }
        }
        assert!(!map.zone(OUTDOOR).unwrap().doors.is_empty());
        assert!(!map.zone(OFFICE).unwrap().doors.is_empty());
    }

    /// 가게마다 걸어 들어가고, 나오면 막히지 않은 문 앞에 선다. 점원은 손님과 마주 선다
    #[test]
    fn every_shop_can_be_walked_into() {
        let map = WorldMap::build();
        let outdoor = map.zone(OUTDOOR).unwrap();
        let mut seen = 0;
        for b in map
            .buildings
            .iter()
            .filter(|b| matches!(b.kind, BuildingKind::Shop | BuildingKind::Tower))
        {
            seen += 1;
            let room = map.zone(b.interior.unwrap()).unwrap();
            let into = outdoor.doors.iter().find(|d| d.to_zone == room.id).unwrap();
            assert!(!room.blockers().any(|r| {
                r.grow(0.35)
                    .contains(into.to_position.x, into.to_position.z)
            }));
            for d in [0.36, 0.5, 1.0] {
                let z = b.door_z() + b.door_side * d;
                assert!(
                    !outdoor
                        .blockers()
                        .any(|r| r.grow(0.34).contains(b.door_x, z))
                );
            }
            let out = room.doors[0];
            assert_eq!(out.to_zone, OUTDOOR);
            let p = out.to_position;
            assert!(!into.trigger.contains(p.x, p.z));
            assert!(
                !outdoor.blockers().any(|r| r.grow(0.3).contains(p.x, p.z)),
                "{:?} 문 앞이 막힘 {p:?}",
                b.sign
            );
            let shop = map.shops.iter().find(|s| s.zone == room.id).unwrap();
            assert!(!shop.stock.is_empty(), "{}", shop.name);
            assert!(horizontal_distance(shop.keeper.position, shop.position) < 2.6);
            // 들어선 자리에서 점원 앞, 모든 의자 곁, 다시 문까지 걸어갈 수 있다
            let walked = walkable(room, into.to_position);
            let near = |p: Vec3, d: f32| walked.iter().any(|w| horizontal_distance(*w, p) < d);
            assert!(near(shop.position, 0.3), "{} {:?}", shop.name, b.footprint);
            assert!(
                near(Vec3::new(0.0, 0.0, room.half_z - 0.5), 0.3),
                "{}",
                shop.name
            );
            for seat in map.seats.iter().filter(|s| s.zone == room.id) {
                assert!(
                    near(seat.position, SEAT_REACH - 0.2),
                    "{} {seat:?}",
                    shop.name
                );
            }
        }
        assert!(seen > 10, "{seen}");
        // 같은 이름의 가게끼리도 여러 모습이 있다
        for t in crate::shops::Theme::ALL {
            let mut looks: Vec<_> = map
                .buildings
                .iter()
                .filter(|b| b.interior.is_some_and(crate::shops::is_shop))
                .map(crate::shops::Plan::of)
                .filter(|p| p.theme == t)
                .map(|p| format!("{:?}{:?}{}", p.fixtures(), p.half(), p.tint()))
                .collect();
            let all = looks.len();
            looks.sort();
            looks.dedup();
            println!("{} {all}곳, 모습 {}가지", t.name(), looks.len());
            assert!(all > 0 && looks.len() * 2 >= all.min(16), "{}", t.name());
        }
    }

    /// 이 자리에서 걸어갈 수 있는 곳들 (0.2m 눈금)
    fn walkable(room: &ZoneDef, from: Vec3) -> Vec<Vec3> {
        const STEP: f32 = 0.2;
        let free = |p: Vec3| {
            p.x.abs() < room.half_x - 0.35
                && p.z.abs() < room.half_z - 0.35
                && !room.blockers().any(|r| r.grow(0.35).contains(p.x, p.z))
        };
        let mut seen = std::collections::HashSet::from([(0i32, 0i32)]);
        let mut open = vec![(0i32, 0i32)];
        let mut out = Vec::new();
        while let Some((i, j)) = open.pop() {
            let p = from + Vec3::new(i as f32, 0.0, j as f32) * STEP;
            if !free(p) {
                continue;
            }
            out.push(p);
            for next in [(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)] {
                if seen.insert(next) {
                    open.push(next);
                }
            }
        }
        out
    }

    /// 주택 문에 닿으면 들어가고, 나와 선 자리는 문에 다시 걸리지 않는다
    #[test]
    fn houses_open_when_touched() {
        let map = WorldMap::build();
        let home = home_zone_of(7);
        assert!(map.at_home_exit(home, Vec3::new(0.0, 0.0, HOME_HALF_Z - 0.4)));
        assert!(!map.at_home_exit(home, map.home_arrival));
        for b in map
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::House)
        {
            let near = |d: f32| Vec3::new(b.door_x, 0.0, b.door_z() + b.door_side * d);
            // 몸(반지름 0.35)이 문까지 막힘없이 닿는다
            for d in [0.36, 0.5, 1.3] {
                let p = near(d);
                let zone = map.zone(OUTDOOR).unwrap();
                assert!(
                    !zone.blockers().any(|r| r.grow(0.34).contains(p.x, p.z)),
                    "{p:?}"
                );
            }
            assert!(map.at_house_door(OUTDOOR, near(0.4)));
            assert!(map.nearest_house_entrance(OUTDOOR, near(0.4)).is_some());
        }
        for e in &map.house_entrances {
            assert!(!map.at_house_door(OUTDOOR, *e));
        }
    }

    #[test]
    fn spawn_plaza_is_walkable() {
        let map = WorldMap::build();
        let outdoor = map.zone(OUTDOOR).unwrap();
        for b in outdoor.blockers() {
            assert!(!b.grow(1.0).contains(0.0, 0.0));
        }
    }

    /// 집 뒷마당 울타리: 집마다 세 줄, 길·문·가로등·경주 깃발·다른 건물을 막지 않는다
    #[test]
    fn yard_fences_stay_out_of_the_way() {
        let map = WorldMap::build();
        let houses = map
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::House)
            .count();
        assert_eq!(map.fences.len(), houses * 3);
        let zone = map.zone(OUTDOOR).unwrap();
        for f in &map.fences {
            let c = f.collider();
            assert!(f.length() > 2.0);
            for r in &map.roads {
                assert!(!overlaps(c, r.grow(1.0)), "길을 막음: {f:?}");
            }
            for d in &zone.doors {
                assert!(!overlaps(c, d.trigger.grow(2.0)), "문을 막음: {f:?}");
            }
            for p in STREET_LAMPS
                .iter()
                .chain(crate::race::CHECKPOINTS.iter())
                .chain([&crate::race::START])
            {
                assert!(!c.grow(2.0).contains(p.x, p.z), "{p:?}");
            }
            for p in &map.props {
                if let Some(r) = p.collider_radius() {
                    assert!(!c.grow(r + 0.6).contains(p.position.x, p.position.z));
                }
            }
        }
        for e in &map.house_entrances {
            assert!(!zone.blockers().any(|b| b.contains(e.x, e.z)));
        }
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.min_x < b.max_x && b.min_x < a.max_x && a.min_z < b.max_z && b.min_z < a.max_z
    }
}
