//! 3D 모델 파일 읽기: glTF 2.0 바이너리(.glb).
//!
//! 모델은 Blender 등에서 만든 우리 오리지널(또는 CC0) 에셋이다.
//! 재질은 기본 색(baseColorFactor)만 쓴다: 툰 셰이더가 명암과 외곽선을 입힌다.
//! 노드 계층의 변환은 조각마다 `transform`으로 넘긴다.

use terrive_math::{Mat4, Vec3};

use crate::Rgb;
use crate::mesh::{MeshData, SkinWeights};

/// 모델의 한 조각 (재질 하나)
#[derive(Debug, Clone)]
pub struct ModelPart {
    /// Blender에서 붙인 물체 이름 (예: "lamp_light")
    pub name: String,
    pub mesh: MeshData,
    pub color: Rgb,
    /// Blender 재질 이름 (예: "wood")
    pub material: String,
    /// 모델 원점 기준 변환
    pub transform: Mat4,
    /// 정점 뼈가 있으면 그 뼈들의 이름 (메시의 뼈 번호 = 이 목록의 자리, glTF 스킨).
    /// 옛 방식 "bend_" 조각은 비어 있다 (뼈 0 = 붙은 뼈, 뼈 1 = 휘는 쪽 뼈).
    pub joints: Vec<String>,
}

/// 이보다 큰 모델은 받지 않는다 (잘못된 파일로 메모리를 다 쓰지 않게)
const MAX_VERTICES: usize = 500_000;

/// .glb 파일 내용에서 조각들을 읽는다
pub fn load_glb(bytes: &[u8]) -> Result<Vec<ModelPart>, String> {
    let doc = gltf::Gltf::from_slice(bytes).map_err(|e| format!("glTF를 읽지 못함: {e}"))?;
    let blob = doc.blob.as_deref();
    let scene = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .ok_or("장면이 없음")?;
    let mut parts = Vec::new();
    let mut vertices = 0;
    for node in scene.nodes() {
        visit(&node, Mat4::IDENTITY, blob, &mut parts, &mut vertices)?;
    }
    if parts.is_empty() {
        return Err("그릴 메시가 없음".into());
    }
    Ok(parts)
}

/// 메시 없는 빈 물체(표시점)의 이름과 위치 (모델 원점 기준). 캐릭터 관절 자리 같은 것.
pub fn load_glb_markers(bytes: &[u8]) -> Result<Vec<(String, Vec3)>, String> {
    let doc = gltf::Gltf::from_slice(bytes).map_err(|e| format!("glTF를 읽지 못함: {e}"))?;
    let scene = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .ok_or("장면이 없음")?;
    let mut out = Vec::new();
    fn walk(node: &gltf::Node, parent: Mat4, out: &mut Vec<(String, Vec3)>) {
        let transform = parent * Mat4::from_flat(flatten(node.transform().matrix()));
        if node.mesh().is_none()
            && let Some(name) = node.name()
        {
            out.push((name.to_string(), transform.transform_point(Vec3::ZERO)));
        }
        for child in node.children() {
            walk(&child, transform, out);
        }
    }
    for node in scene.nodes() {
        walk(&node, Mat4::IDENTITY, &mut out);
    }
    Ok(out)
}

fn visit(
    node: &gltf::Node,
    parent: Mat4,
    blob: Option<&[u8]>,
    out: &mut Vec<ModelPart>,
    vertices: &mut usize,
) -> Result<(), String> {
    let local = Mat4::from_flat(flatten(node.transform().matrix()));
    let transform = parent * local;
    if let Some(mesh) = node.mesh() {
        let name = node.name().or(mesh.name()).unwrap_or("").to_string();
        // glTF 스킨: 정점이 뼈 마디(노드)를 따른다. 뼈 자리는 게임이 이름으로 맞춘다
        let joints: Vec<String> = node
            .skin()
            .map(|s| {
                s.joints()
                    .map(|j| j.name().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = primitive.reader(|buffer| match buffer.source() {
                gltf::buffer::Source::Bin => blob,
                // 바깥 파일은 읽지 않는다 (.glb 한 파일에 다 들어 있어야 한다)
                gltf::buffer::Source::Uri(_) => None,
            });
            let positions: Vec<Vec3> = reader
                .read_positions()
                .ok_or("위치가 없는 메시")?
                .map(|p| Vec3::new(p[0], p[1], p[2]))
                .collect();
            *vertices += positions.len();
            if *vertices > MAX_VERTICES {
                return Err("모델이 너무 큼".into());
            }
            let has_split = reader.read_normals().is_none();
            let normals = reader
                .read_normals()
                .map(|n| n.map(|n| Vec3::new(n[0], n[1], n[2])).collect());
            let indices = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            let mat = primitive.material();
            let c = mat.pbr_metallic_roughness().base_color_factor();
            out.push(ModelPart {
                name: name.clone(),
                mesh: {
                    let mesh = MeshData::from_triangles(positions, normals, indices)?;
                    // 정점 색: 법선이 없어 정점을 면마다 나눈 경우는 색을 쓰지 않는다
                    // 알파는 두 번째 뼈 쪽 무게로 쓴다 (캐릭터 관절, 이름에 "bend_"가 있는 조각만)
                    let bends = name.contains("bend_") && joints.is_empty();
                    let mesh = match reader.read_colors(0) {
                        Some(c) if !has_split => {
                            let rgba: Vec<[f32; 4]> = c.into_rgba_f32().collect();
                            let mesh = mesh
                                .with_colors(rgba.iter().map(|c| [c[0], c[1], c[2]]).collect())?;
                            if bends {
                                mesh.with_bend_weights(rgba.iter().map(|c| c[3]).collect())?
                            } else {
                                mesh
                            }
                        }
                        _ => mesh,
                    };
                    // 스킨 정점 뼈 (뼈 4개까지, 무게 합 1)
                    match (reader.read_joints(0), reader.read_weights(0)) {
                        (Some(j), Some(w)) if !joints.is_empty() && !has_split => {
                            let skin = j
                                .into_u16()
                                .zip(w.into_f32())
                                .map(|(j, w)| {
                                    let pairs: Vec<(u8, f32)> =
                                        (0..4).map(|k| (j[k].min(255) as u8, w[k])).collect();
                                    SkinWeights::from_pairs(&pairs)
                                })
                                .collect();
                            mesh.with_skin(skin)?
                        }
                        _ => mesh,
                    }
                },
                color: [c[0], c[1], c[2]],
                material: mat.name().unwrap_or("").to_string(),
                transform,
                joints: joints.clone(),
            });
        }
    }
    for child in node.children() {
        visit(&child, transform, blob, out, vertices)?;
    }
    Ok(())
}

fn flatten(m: [[f32; 4]; 4]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for (i, col) in m.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(col);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 삼각형 하나짜리 .glb를 손으로 만든다 (노드가 위로 2만큼 옮겨져 있음)
    fn tiny_glb() -> Vec<u8> {
        let mut bin = Vec::new();
        for v in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for x in v {
                bin.extend_from_slice(&x.to_le_bytes());
            }
        }
        for i in [0u16, 1, 2, 0] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        let json = r#"{
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "leaf", "mesh": 0, "translation": [0, 2, 0]}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]}],
            "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [0.2, 0.6, 0.3, 1]}}],
            "buffers": [{"byteLength": 44}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 6}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                 "min": [0, 0, 0], "max": [1, 1, 0]},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}
            ]
        }"#;
        let mut json = json.as_bytes().to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut out = Vec::new();
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&json);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        out
    }

    #[test]
    fn reads_a_triangle_with_color_and_transform() {
        let parts = load_glb(&tiny_glb()).unwrap();
        assert_eq!(parts.len(), 1);
        let p = &parts[0];
        assert_eq!(p.name, "leaf");
        assert_eq!(p.color, [0.2, 0.6, 0.3]);
        // 법선이 없으므로 면 법선으로 각진 정점 3개
        assert_eq!(p.mesh.vertex_count(), 3);
        let up = p.transform.transform_point(Vec3::ZERO);
        assert!((up - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-6);
    }

    #[test]
    fn rejects_garbage() {
        assert!(load_glb(b"not a model").is_err());
        let mut broken = tiny_glb();
        broken.truncate(40);
        assert!(load_glb(&broken).is_err());
    }
}
