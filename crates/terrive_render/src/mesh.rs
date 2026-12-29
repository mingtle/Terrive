//! 메시 데이터와 기본 도형. 정점 = 위치(3) + 법선(3) + 외곽선용 부드러운 법선(3) + 정점 색(3) + 텍스처 좌표(2)
//! + 뼈 번호(4) + 뼈 무게(4)

use std::collections::HashMap;

use terrive_math::{Mat4, Vec3};

pub(crate) const FLOATS_PER_VERTEX: usize = 22;

/// 정점 하나가 따르는 뼈 (최대 4개): 뼈 번호와 무게. 무게의 합은 1.
/// 뼈 번호는 그릴 때 넘기는 뼈 변환 목록(팔레트) 안의 자리다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinWeights {
    pub joints: [u8; 4],
    pub weights: [f32; 4],
}

impl SkinWeights {
    /// 뼈 하나만 그대로 따른다
    pub fn rigid(joint: u8) -> Self {
        Self {
            joints: [joint, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }
    }

    /// (뼈, 무게) 목록에서 무게가 큰 넷을 골라 합이 1이 되게 맞춘다
    pub fn from_pairs(pairs: &[(u8, f32)]) -> Self {
        let mut top: Vec<(u8, f32)> = pairs.iter().copied().filter(|p| p.1 > 0.0).collect();
        top.sort_by(|a, b| b.1.total_cmp(&a.1));
        top.truncate(4);
        let sum: f32 = top.iter().map(|p| p.1).sum();
        let mut out = Self {
            joints: [0; 4],
            weights: [0.0; 4],
        };
        if sum <= 0.0 {
            out.weights[0] = 1.0;
            return out;
        }
        for (i, (j, w)) in top.into_iter().enumerate() {
            out.joints[i] = j;
            out.weights[i] = w / sum;
        }
        out
    }
}

/// 텍스처 좌표가 없는 정점 (셰이더가 위치로 펼친다)
const NO_UV: [f32; 2] = [-1.0, -1.0];
/// 모서리를 둥글게 칠할 상자 표시 (텍스처 좌표는 없는 것과 같다)
const ROUND_UV: [f32; 2] = [-2.0, -2.0];

#[derive(Debug, Clone, Default)]
pub struct MeshData {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    /// 정점 색 (선형 RGB). 비어 있으면 모두 흰색. 그릴 때 물체 색과 곱한다.
    colors: Vec<[f32; 3]>,
    /// 텍스처 좌표 (잎 카드처럼 그림을 오려 붙이는 것만). 비어 있으면 없음.
    uvs: Vec<[f32; 2]>,
    /// 정점마다 따르는 뼈 (캐릭터). 비어 있으면 뼈 없이 물체 변환만 쓴다.
    skin: Vec<SkinWeights>,
    pub(crate) indices: Vec<u32>,
}

impl MeshData {
    /// 정점 색을 붙인다 (정점 수와 같아야 한다)
    pub fn with_colors(mut self, colors: Vec<[f32; 3]>) -> Result<MeshData, String> {
        if colors.len() != self.positions.len() {
            return Err("정점 색 수가 정점 수와 다름".into());
        }
        self.colors = colors;
        Ok(self)
    }

    /// 텍스처 좌표를 붙인다 (정점 수와 같아야 한다)
    pub fn with_uvs(mut self, uvs: Vec<[f32; 2]>) -> Result<MeshData, String> {
        if uvs.len() != self.positions.len() {
            return Err("텍스처 좌표 수가 정점 수와 다름".into());
        }
        self.uvs = uvs;
        Ok(self)
    }

    /// 정점마다 따르는 뼈를 붙인다 (정점 수와 같아야 한다)
    pub fn with_skin(mut self, skin: Vec<SkinWeights>) -> Result<MeshData, String> {
        if skin.len() != self.positions.len() {
            return Err("정점 뼈 수가 정점 수와 다름".into());
        }
        self.skin = skin;
        Ok(self)
    }

    /// 두 뼈 사이에서 휘는 옛 방식 (뼈 0 = 붙은 뼈, 뼈 1 = 휘는 쪽 뼈, 정점마다 뼈 1 쪽 무게)
    pub fn with_bend_weights(self, weights: Vec<f32>) -> Result<MeshData, String> {
        let skin = weights
            .into_iter()
            .map(|w| {
                let w = w.clamp(0.0, 1.0);
                SkinWeights {
                    joints: [0, 1, 0, 0],
                    weights: [1.0 - w, w, 0.0, 0.0],
                }
            })
            .collect();
        self.with_skin(skin)
    }

    /// 뼈 번호를 바꾼다 (모델 파일의 뼈 자리 → 그릴 때의 팔레트 자리). 정점 뼈가 없으면 모두 rigid
    pub fn map_joints(&mut self, map: impl Fn(u8) -> u8, rigid: u8) {
        if self.skin.is_empty() {
            self.skin = vec![SkinWeights::rigid(rigid); self.positions.len()];
            return;
        }
        for s in &mut self.skin {
            for (j, w) in s.joints.iter_mut().zip(s.weights) {
                *j = if w > 0.0 { map(*j) } else { 0 };
            }
        }
    }

    pub fn has_skin(&self) -> bool {
        !self.skin.is_empty()
    }

    pub fn skin_of(&self, i: usize) -> SkinWeights {
        self.skin.get(i).copied().unwrap_or(SkinWeights::rigid(0))
    }

    pub fn uv(&self, i: usize) -> [f32; 2] {
        self.uvs.get(i).copied().unwrap_or(NO_UV)
    }

    pub fn color(&self, i: usize) -> [f32; 3] {
        self.colors.get(i).copied().unwrap_or([1.0; 3])
    }

    fn push_vertex(&mut self, p: Vec3, n: Vec3) -> u32 {
        self.positions.push(p);
        self.normals.push(n);
        (self.positions.len() - 1) as u32
    }

    fn push_tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    /// 사각형 한 장. u × v 방향이 앞면.
    fn push_quad(&mut self, corner: Vec3, u: Vec3, v: Vec3) {
        let n = u.cross(v).normalize();
        let a = self.push_vertex(corner, n);
        let b = self.push_vertex(corner + u, n);
        let c = self.push_vertex(corner + u + v, n);
        let d = self.push_vertex(corner + v, n);
        self.push_tri(a, b, c);
        self.push_tri(a, c, d);
    }

    /// 이미 만들어진 삼각형 목록으로 만든다 (모델 파일에서 읽은 것).
    /// 법선이 없으면 면 법선으로 각지게 만든다.
    pub fn from_triangles(
        positions: Vec<Vec3>,
        normals: Option<Vec<Vec3>>,
        indices: Vec<u32>,
    ) -> Result<MeshData, String> {
        if !indices.len().is_multiple_of(3) {
            return Err("삼각형 수가 맞지 않음".into());
        }
        if indices.iter().any(|&i| i as usize >= positions.len()) {
            return Err("정점 번호가 범위를 벗어남".into());
        }
        match normals {
            Some(normals) if normals.len() == positions.len() => Ok(MeshData {
                positions,
                normals,
                colors: Vec::new(),
                uvs: Vec::new(),
                skin: Vec::new(),
                indices,
            }),
            Some(_) => Err("법선 수가 정점 수와 다름".into()),
            None => {
                // 면마다 정점을 따로 두어 각진 명암
                let mut m = MeshData::default();
                for t in indices.chunks(3) {
                    let [a, b, c] = [0, 1, 2].map(|i| positions[t[i] as usize]);
                    let n = (b - a).cross(c - a).normalize();
                    let (i, j, k) = (
                        m.push_vertex(a, n),
                        m.push_vertex(b, n),
                        m.push_vertex(c, n),
                    );
                    m.push_tri(i, j, k);
                }
                Ok(m)
            }
        }
    }

    /// 다른 메시를 변환해서 이 메시에 붙인다. 여러 조각을 한 번에 그리도록 합칠 때 쓴다.
    pub fn append(&mut self, other: &MeshData, transform: Mat4) {
        let base = self.positions.len() as u32;
        // 한쪽에만 정점 색이 있으면 다른 쪽은 흰색으로 채운다
        if !self.colors.is_empty() || !other.colors.is_empty() {
            self.colors.resize(self.positions.len(), [1.0; 3]);
            self.colors
                .extend((0..other.positions.len()).map(|i| other.color(i)));
        }
        if !self.skin.is_empty() || !other.skin.is_empty() {
            self.skin
                .resize(self.positions.len(), SkinWeights::rigid(0));
            self.skin
                .extend((0..other.positions.len()).map(|i| other.skin_of(i)));
        }
        if !self.uvs.is_empty() || !other.uvs.is_empty() {
            self.uvs.resize(self.positions.len(), NO_UV);
            self.uvs
                .extend((0..other.positions.len()).map(|i| other.uv(i)));
        }
        // 법선은 역행렬의 전치로 옮겨야 늘린 모양에서도 면에 수직이다
        let inv = transform.inverse().unwrap_or(Mat4::IDENTITY);
        let c = inv.cols;
        self.positions.extend(
            other
                .positions
                .iter()
                .map(|p| transform.transform_point(*p)),
        );
        self.normals.extend(other.normals.iter().map(|n| {
            let m = Vec3::new(
                c[0][0] * n.x + c[0][1] * n.y + c[0][2] * n.z,
                c[1][0] * n.x + c[1][1] * n.y + c[1][2] * n.z,
                c[2][0] * n.x + c[2][1] * n.y + c[2][2] * n.z,
            );
            if m.length() > 1e-12 {
                m.normalize()
            } else {
                *n
            }
        }));
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    pub fn positions(&self) -> &[Vec3] {
        &self.positions
    }

    /// 정점 위치와 법선
    pub fn positions_and_normals(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        self.positions
            .iter()
            .copied()
            .zip(self.normals.iter().copied())
    }

    /// 삼각형 정점 번호
    pub fn index_list(&self) -> &[u32] {
        &self.indices
    }

    /// 정점의 자리와 법선만 바꾼다 (색·뼈·이음은 그대로)
    pub fn set_shape(&mut self, positions: Vec<Vec3>, normals: Vec<Vec3>) {
        assert_eq!(positions.len(), self.positions.len());
        assert_eq!(normals.len(), self.positions.len());
        (self.positions, self.normals) = (positions, normals);
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// 모든 정점을 감싸는 상자 (최소, 최대)
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = *self.positions.first()?;
        Some(self.positions.iter().fold((first, first), |(lo, hi), p| {
            (
                Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        }))
    }

    /// 고른 삼각형만 남긴다 (쓰지 않는 정점은 버린다)
    pub fn filter(&self, keep: impl Fn([usize; 3]) -> bool) -> MeshData {
        let mut out = MeshData::default();
        let mut map = vec![u32::MAX; self.positions.len()];
        for t in self.indices.chunks(3) {
            let t = [t[0] as usize, t[1] as usize, t[2] as usize];
            if !keep(t) {
                continue;
            }
            for i in t {
                if map[i] == u32::MAX {
                    map[i] = out.positions.len() as u32;
                    out.positions.push(self.positions[i]);
                    out.normals.push(self.normals[i]);
                    if !self.colors.is_empty() {
                        out.colors.push(self.colors[i]);
                    }
                    if !self.uvs.is_empty() {
                        out.uvs.push(self.uvs[i]);
                    }
                    if !self.skin.is_empty() {
                        out.skin.push(self.skin[i]);
                    }
                }
                out.indices.push(map[i]);
            }
        }
        out
    }

    /// 서로 이어진 덩어리마다 나눈다 (같은 자리의 정점은 이어진 것으로 본다)
    pub fn pieces(&self) -> Vec<MeshData> {
        fn root(up: &mut [usize], mut i: usize) -> usize {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        }
        let mut same: HashMap<[i32; 3], usize> = HashMap::new();
        let weld: Vec<usize> = self
            .positions
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let key = [p.x, p.y, p.z].map(|c| (c * 1e5).round() as i32);
                *same.entry(key).or_insert(i)
            })
            .collect();
        let mut up: Vec<usize> = (0..self.positions.len()).collect();
        for t in self.indices.chunks(3) {
            let a = root(&mut up, weld[t[0] as usize]);
            for i in [t[1], t[2]] {
                let b = root(&mut up, weld[i as usize]);
                up[b] = a;
            }
        }
        let of: Vec<usize> = weld.iter().map(|w| root(&mut up, *w)).collect();
        let mut roots = Vec::new();
        for t in self.indices.chunks(3) {
            let r = of[t[0] as usize];
            if !roots.contains(&r) {
                roots.push(r);
            }
        }
        roots
            .into_iter()
            .map(|r| self.filter(|t| of[t[0]] == r))
            .collect()
    }

    /// 정점마다 자리를 옮긴다. 법선은 새 모양에서 다시 구한다 (같은 자리는 부드럽게 이어진다)
    pub fn map_positions(&mut self, f: impl Fn(Vec3) -> Vec3) {
        for p in &mut self.positions {
            *p = f(*p);
        }
        let key = |p: Vec3| [p.x, p.y, p.z].map(|c| (c * 1e5).round() as i32);
        let mut sum: HashMap<[i32; 3], Vec3> = HashMap::new();
        for t in self.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| self.positions[t[i] as usize]);
            let n = (b - a).cross(c - a);
            for v in [a, b, c] {
                *sum.entry(key(v)).or_default() += n;
            }
        }
        for (p, n) in self.positions.iter().zip(&mut self.normals) {
            if let Some(s) = sum.get(&key(*p)).filter(|s| s.length() > 1e-12) {
                *n = s.normalize();
            }
        }
    }

    /// 정점 색의 평균 (없으면 흰색)
    pub fn mean_color(&self) -> [f32; 3] {
        let n = self.positions.len().max(1) as f32;
        let mut sum = [0.0; 3];
        for i in 0..self.positions.len() {
            let c = self.color(i);
            for (s, c) in sum.iter_mut().zip(c) {
                *s += c / n;
            }
        }
        sum
    }

    /// XZ 평면, 중심 원점, 위(+Y)를 향함.
    pub fn plane(size: f32, divisions: u32) -> MeshData {
        let mut m = MeshData::default();
        let step = size / divisions as f32;
        let half = size * 0.5;
        for i in 0..divisions {
            for j in 0..divisions {
                let corner = Vec3::new(-half + i as f32 * step, 0.0, -half + j as f32 * step);
                m.push_quad(corner, Vec3::Z * step, Vec3::X * step);
            }
        }
        m
    }

    /// 한 변 1, 중심 원점.
    pub fn cube() -> MeshData {
        let mut m = MeshData::default();
        let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
        let faces = [
            (x, y, z),
            (-x, z, y),
            (y, z, x),
            (-y, x, z),
            (z, x, y),
            (-z, y, x),
        ];
        for (n, u, v) in faces {
            let corner = n * 0.5 - u * 0.5 - v * 0.5;
            m.push_quad(corner, u, v);
        }
        m
    }

    /// 한 변 1, 중심 원점. 셰이더가 늘린 크기에 맞춰 모서리를 둥글게 칠한다
    /// (모양은 상자 그대로, 모서리 가까이에서 법선만 둥글게 휜다).
    pub fn rounded_box() -> MeshData {
        let mut m = MeshData::cube();
        m.uvs = vec![ROUND_UV; m.positions.len()];
        m
    }

    /// 지름 1, 중심 원점.
    pub fn sphere(segments: u32, rings: u32) -> MeshData {
        let mut m = MeshData::default();
        for r in 0..=rings {
            let phi = std::f32::consts::PI * r as f32 / rings as f32;
            for s in 0..=segments {
                let theta = std::f32::consts::TAU * s as f32 / segments as f32;
                let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
                m.push_vertex(n * 0.5, n);
            }
        }
        let row = segments + 1;
        for r in 0..rings {
            for s in 0..segments {
                let a = r * row + s;
                let b = a + row;
                let c = a + 1;
                let d = b + 1;
                m.push_tri(a, c, b);
                m.push_tri(c, d, b);
            }
        }
        m
    }

    /// 밑면 지름 1 (y=0), 꼭대기 y=1. 면마다 각진 로우폴리 명암.
    pub fn cone(segments: u32) -> MeshData {
        let mut m = MeshData::default();
        let apex = Vec3::new(0.0, 1.0, 0.0);
        let ring = |i: u32| {
            let t = std::f32::consts::TAU * i as f32 / segments as f32;
            Vec3::new(t.cos() * 0.5, 0.0, t.sin() * 0.5)
        };
        for i in 0..segments {
            let (p0, p1) = (ring(i), ring(i + 1));
            let n = (apex - p0).cross(p1 - p0).normalize();
            let a = m.push_vertex(p0, n);
            let b = m.push_vertex(apex, n);
            let c = m.push_vertex(p1, n);
            m.push_tri(a, b, c);

            let down = -Vec3::Y;
            let a = m.push_vertex(Vec3::ZERO, down);
            let b = m.push_vertex(p0, down);
            let c = m.push_vertex(p1, down);
            m.push_tri(a, b, c);
        }
        m
    }

    /// GPU로 보낼 정점 배열. 같은 위치의 법선을 평균내 외곽선용 법선을 만든다
    /// (각진 모서리에서 외곽선이 끊어지지 않게 하기 위함).
    pub(crate) fn vertex_floats(&self) -> Vec<f32> {
        let key = |p: Vec3| (p.x.to_bits(), p.y.to_bits(), p.z.to_bits());
        let mut sums: HashMap<(u32, u32, u32), Vec3> = HashMap::new();
        for (p, n) in self.positions.iter().zip(&self.normals) {
            *sums.entry(key(*p)).or_default() += *n;
        }
        let mut out = Vec::with_capacity(self.positions.len() * FLOATS_PER_VERTEX);
        for (i, (p, n)) in self.positions.iter().zip(&self.normals).enumerate() {
            let smooth = sums[&key(*p)].normalize();
            let c = self.color(i);
            let uv = self.uv(i);
            let s = self.skin_of(i);
            out.extend_from_slice(&[
                p.x,
                p.y,
                p.z,
                n.x,
                n.y,
                n.z,
                smooth.x,
                smooth.y,
                smooth.z,
                c[0],
                c[1],
                c[2],
                uv[0],
                uv[1],
                s.joints[0] as f32,
                s.joints[1] as f32,
                s.joints[2] as f32,
                s.joints[3] as f32,
                s.weights[0],
                s.weights[1],
                s.weights[2],
                s.weights[3],
            ]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 모든 삼각형의 감김 방향이 바깥(법선 방향)을 향하는지 확인
    fn assert_outward(m: &MeshData) {
        for t in m.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
            let face = (b - a).cross(c - a);
            assert!(face.dot(m.normals[t[0] as usize]) > 0.0, "뒤집힌 삼각형");
        }
    }

    /// 정점 뼈는 합쳐도 정점마다 그대로 남고, 뼈 없는 조각은 뼈 0을 그대로 따른다
    #[test]
    fn append_keeps_skin() {
        let a = MeshData::cube();
        let n = a.positions.len();
        let b = MeshData::cube().with_bend_weights(vec![0.25; n]).unwrap();
        let mut m = a.clone();
        m.append(&b, Mat4::IDENTITY);
        assert_eq!(m.skin_of(0), SkinWeights::rigid(0));
        assert_eq!(m.skin_of(n).weights, [0.75, 0.25, 0.0, 0.0]);
        let floats = m.vertex_floats();
        assert_eq!(floats.len(), m.positions.len() * FLOATS_PER_VERTEX);
        let v = &floats[n * FLOATS_PER_VERTEX..(n + 1) * FLOATS_PER_VERTEX];
        assert_eq!(&v[14..], &[0.0, 1.0, 0.0, 0.0, 0.75, 0.25, 0.0, 0.0]);
    }

    /// 무게가 큰 넷만 남기고 합을 1로, 번호는 팔레트 자리로 바뀐다
    #[test]
    fn skin_weights_keep_four_strongest() {
        let s = SkinWeights::from_pairs(&[(1, 0.1), (2, 0.4), (3, 0.2), (4, 0.2), (5, 0.1)]);
        assert_eq!(s.joints[0], 2);
        assert!((s.weights.iter().sum::<f32>() - 1.0).abs() < 1e-6);
        let mut m = MeshData::cube().with_skin(vec![s; 24]).unwrap();
        m.map_joints(|j| j + 10, 0);
        assert_eq!(m.skin_of(0).joints[0], 12);
        let mut rigid = MeshData::cube();
        rigid.map_joints(|j| j, 7);
        assert_eq!(rigid.skin_of(3), SkinWeights::rigid(7));
    }

    /// 붙인 조각은 변환된 위치에 있고, 늘려도 법선이 면에 수직이며 감김이 유지된다
    #[test]
    fn append_bakes_transform() {
        let mut m = MeshData::default();
        m.append(&MeshData::cube(), Mat4::IDENTITY);
        let t = Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0))
            * Mat4::from_scale(Vec3::new(4.0, 1.0, 1.0));
        m.append(&MeshData::cube(), t);
        assert_eq!(m.vertex_count(), 48);
        assert_eq!(m.indices.len(), 72);
        let (lo, hi) = m.bounds().unwrap();
        assert!((lo.x + 0.5).abs() < 1e-5 && (hi.x - 7.0).abs() < 1e-5);
        assert_outward(&m);
        for n in &m.normals {
            assert!((n.length() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn winding() {
        assert_outward(&MeshData::cube());
        assert_outward(&MeshData::rounded_box());
        assert_outward(&MeshData::plane(10.0, 4));
        assert_outward(&MeshData::cone(8));
        let s = MeshData::sphere(12, 8);
        // 극점의 퇴화 삼각형은 제외
        for t in s.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| s.positions[t[i] as usize]);
            let face = (b - a).cross(c - a);
            if face.length() > 1e-6 {
                assert!(face.dot(a + b + c) > 0.0);
            }
        }
    }
}
