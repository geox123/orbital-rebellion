use std::fs;
use std::path::Path;

use glam::{Quat, U16Vec3, UVec3, Vec2, Vec3, Vec3A};
use polyanya::RecastFullMesh;
use rerecast::{
    Aabb3d, AreaType, ConfigBuilder, DetailNavmesh, HeightfieldBuilder, PolygonNavmesh, RegionId,
    SubMesh, TriMesh,
};

use crate::EngineError;
use crate::scene::{ColliderSpec, SectorScene};

const NAV_MAGIC: &[u8; 8] = b"ORNAV001";

/// Actor clearance category baked into its own isolated binary `.nav` map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum NavActorScale {
    Pilot = 1,
    Frame = 2,
}

impl NavActorScale {
    fn from_byte(b: u8) -> Result<Self, EngineError> {
        match b {
            1 => Ok(Self::Pilot),
            2 => Ok(Self::Frame),
            other => Err(EngineError::Nav(format!("unknown nav actor scale byte: {other}"))),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pilot => "1.8m Pilot",
            Self::Frame => "7.0m Frame",
        }
    }
}

/// Offline Recast baking parameters for one actor clearance.
#[derive(Clone, Copy, Debug)]
pub struct NavBakePreset {
    pub scale: NavActorScale,
    pub agent_radius: f32,
    pub agent_height: f32,
    pub walkable_climb: f32,
    pub walkable_slope_deg: f32,
    pub cell_size_fraction: f32,
    pub cell_height_fraction: f32,
    pub min_region_size: u16,
    pub merge_region_size: u16,
}

impl NavBakePreset {
    pub fn for_scale(scale: NavActorScale) -> Self {
        match scale {
            NavActorScale::Pilot => Self {
                scale,
                agent_radius: 0.40,
                agent_height: 1.80,
                walkable_climb: 0.40,
                walkable_slope_deg: 45.0,
                cell_size_fraction: 2.0,
                cell_height_fraction: 4.0,
                min_region_size: 4,
                merge_region_size: 10,
            },
            NavActorScale::Frame => Self {
                scale,
                agent_radius: 1.65,
                agent_height: 7.00,
                walkable_climb: 0.65,
                walkable_slope_deg: 35.0,
                cell_size_fraction: 5.0,
                cell_height_fraction: 8.0,
                min_region_size: 5,
                merge_region_size: 12,
            },
        }
    }
}

/// Serialized and query-ready navigation map for a single actor clearance.
#[derive(Clone, Debug)]
pub struct BakedNavMap {
    scale: NavActorScale,
    agent_radius: f32,
    agent_height: f32,
    walkable_climb: f32,
    walkable_slope_deg: f32,
    poly_mesh: PolygonNavmesh,
    detail_mesh: DetailNavmesh,
    mesh: polyanya::Mesh,
}

impl BakedNavMap {
    pub fn scale(&self) -> NavActorScale {
        self.scale
    }

    pub fn agent_radius(&self) -> f32 {
        self.agent_radius
    }

    pub fn agent_height(&self) -> f32 {
        self.agent_height
    }

    pub fn polygon_count(&self) -> usize {
        self.poly_mesh.polygon_count()
    }

    /// Computes a 3D height-aware any-angle path from `from` to `to`, returning `None`
    /// if either endpoint is off-mesh or disconnected at this actor clearance.
    pub fn find_path(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        self.mesh.path_3d(from, to)
    }

    pub fn nearest_point(&self, pos: Vec3) -> Option<Vec3> {
        if let Some(c) = self.mesh.get_closest_point_at_height(pos, pos.y)
            && let Some(p) = c.position_with_height(&self.mesh)
        {
            return Some(p);
        }
        self.mesh
            .get_closest_point(Vec2::new(pos.x, pos.z))
            .and_then(|c| c.position_with_height(&self.mesh))
    }

    pub fn is_reachable(&self, from: Vec3, to: Vec3) -> bool {
        self.find_path(from, to).is_some()
    }

    /// Finds a path from `from` to `goal`, falling back to the closest *reachable* polygon
    /// centroid on this navmap (by horizontal distance to `goal`) when `goal` lies off-mesh
    /// or on a disconnected elevated island (e.g., a 1.8m-only balcony).
    pub fn find_path_to_closest_reachable(&self, from: Vec3, goal: Vec3) -> Option<Vec<Vec3>> {
        let start = self.nearest_point(from).unwrap_or(from);
        let direct_goal = self.nearest_point(goal).unwrap_or(goal);
        if let Some(path) = self.find_path(start, direct_goal) {
            return Some(path);
        }
        let mut centroids: Vec<Vec3> = self
            .detail_mesh
            .meshes
            .iter()
            .filter_map(|sub| {
                let start_idx = sub.base_vertex_index as usize;
                let end_idx = start_idx.checked_add(sub.vertex_count as usize)?;
                let verts = self.detail_mesh.vertices.get(start_idx..end_idx)?;
                if verts.is_empty() {
                    return None;
                }
                let sum: Vec3 = verts.iter().copied().sum();
                Some(sum / verts.len() as f32)
            })
            .collect();
        centroids.sort_by(|a, b| {
            let da = (a.x - goal.x).powi(2) + (a.z - goal.z).powi(2);
            let db = (b.x - goal.x).powi(2) + (b.z - goal.z).powi(2);
            da.total_cmp(&db)
                .then_with(|| (a.y - start.y).abs().total_cmp(&(b.y - start.y).abs()))
        });
        for centroid in centroids {
            if let Some(path) = self.find_path(start, centroid) {
                return Some(path);
            }
        }
        None
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4096);
        out.extend_from_slice(NAV_MAGIC);
        out.push(self.scale as u8);
        write_f32(&mut out, self.agent_radius);
        write_f32(&mut out, self.agent_height);
        write_f32(&mut out, self.walkable_climb);
        write_f32(&mut out, self.walkable_slope_deg);
        write_poly_mesh(&mut out, &self.poly_mesh);
        write_detail_mesh(&mut out, &self.detail_mesh);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EngineError> {
        let mut r = ByteReader::new(bytes);
        let magic = r.read_bytes(8)?;
        if magic != NAV_MAGIC {
            return Err(EngineError::Nav("invalid .nav magic header".to_string()));
        }
        let scale = NavActorScale::from_byte(r.read_u8()?)?;
        let agent_radius = r.read_f32()?;
        let agent_height = r.read_f32()?;
        let walkable_climb = r.read_f32()?;
        let walkable_slope_deg = r.read_f32()?;
        for (name, val) in [
            ("agent_radius", agent_radius),
            ("agent_height", agent_height),
            ("walkable_climb", walkable_climb),
            ("walkable_slope_deg", walkable_slope_deg),
        ] {
            if !val.is_finite() || val <= 0.0 {
                return Err(EngineError::Nav(format!(
                    "invalid .nav header {name}: {val}"
                )));
            }
        }
        let expected = NavBakePreset::for_scale(scale);
        if (agent_height - expected.agent_height).abs() > 1e-3
            || (agent_radius - expected.agent_radius).abs() > 1e-3
        {
            return Err(EngineError::Nav(format!(
                ".nav clearance mismatch for {:?}: got height={agent_height} radius={agent_radius}",
                scale
            )));
        }
        let poly_mesh = read_poly_mesh(&mut r)?;
        if poly_mesh.polygon_count() == 0 {
            return Err(EngineError::Nav(".nav file contains zero polygons".to_string()));
        }
        let detail_mesh = read_detail_mesh(&mut r)?;
        if r.pos != bytes.len() {
            return Err(EngineError::Nav(format!(
                "unexpected trailing bytes in .nav file: {} unread",
                bytes.len() - r.pos
            )));
        }
        let mesh = build_polyanya_mesh(poly_mesh.clone(), detail_mesh.clone())?;
        Ok(Self {
            scale,
            agent_radius,
            agent_height,
            walkable_climb,
            walkable_slope_deg,
            poly_mesh,
            detail_mesh,
            mesh,
        })
    }

    pub fn save_file(&self, path: impl AsRef<Path>) -> Result<usize, EngineError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| EngineError::Io {
                path: parent.display().to_string(),
                source,
            })?;
        }
        let bytes = self.to_bytes();
        let len = bytes.len();
        fs::write(path, bytes).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok(len)
    }

    pub fn load_file(path: impl AsRef<Path>) -> Result<Self, EngineError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|source| EngineError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_bytes(&bytes)
    }
}

/// Separate `1.8m` Pilot and `7.0m` Tactical Frame navigation maps (never merged).
#[derive(Clone, Debug)]
pub struct DualScaleNavMaps {
    pub pilot: BakedNavMap,
    pub frame: BakedNavMap,
}

impl DualScaleNavMaps {
    pub fn bake_for_scene(scene: &SectorScene) -> Result<Self, EngineError> {
        Ok(Self {
            pilot: bake_nav_map(scene, NavActorScale::Pilot)?,
            frame: bake_nav_map(scene, NavActorScale::Frame)?,
        })
    }

    pub fn load_files(
        pilot_path: impl AsRef<Path>,
        frame_path: impl AsRef<Path>,
    ) -> Result<Self, EngineError> {
        let pilot = BakedNavMap::load_file(pilot_path)?;
        if pilot.scale() != NavActorScale::Pilot {
            return Err(EngineError::Nav(format!(
                "expected Pilot (1.8m) navmap, got {:?}",
                pilot.scale()
            )));
        }
        let frame = BakedNavMap::load_file(frame_path)?;
        if frame.scale() != NavActorScale::Frame {
            return Err(EngineError::Nav(format!(
                "expected Frame (7.0m) navmap, got {:?}",
                frame.scale()
            )));
        }
        Ok(Self { pilot, frame })
    }
}

/// Converts static `SectorScene` colliders into a single CCW `rerecast::TriMesh`.
pub fn scene_colliders_to_trimesh(scene: &SectorScene) -> TriMesh {
    let mut vertices: Vec<Vec3A> = Vec::new();
    let mut indices: Vec<UVec3> = Vec::new();

    for sc in &scene.colliders {
        match &sc.spec {
            ColliderSpec::Cuboid {
                center,
                rotation,
                half_extents,
            } => {
                push_oriented_box(&mut vertices, &mut indices, *center, *rotation, *half_extents);
            }
            ColliderSpec::Trimesh {
                vertices: vs,
                indices: tris,
            } => {
                let base = vertices.len() as u32;
                vertices.extend(vs.iter().map(|&v| Vec3A::from(v)));
                for &[a, b, c] in tris {
                    indices.push(UVec3::new(base + a, base + b, base + c));
                }
            }
            ColliderSpec::ConvexHull { vertices: vs } => {
                if vs.is_empty() {
                    continue;
                }
                let mut min = Vec3::splat(f32::INFINITY);
                let mut max = Vec3::splat(f32::NEG_INFINITY);
                for &v in vs {
                    min = min.min(v);
                    max = max.max(v);
                }
                let center = (min + max) * 0.5;
                let half_extents = ((max - min) * 0.5).max(Vec3::splat(0.05));
                push_oriented_box(&mut vertices, &mut indices, center, Quat::IDENTITY, half_extents);
            }
        }
    }

    let area_types = vec![AreaType::NOT_WALKABLE; indices.len()];
    TriMesh {
        vertices,
        indices,
        area_types,
    }
}

fn push_oriented_box(
    vertices: &mut Vec<Vec3A>,
    indices: &mut Vec<UVec3>,
    center: Vec3,
    rotation: Quat,
    half_extents: Vec3,
) {
    let h = half_extents;
    let local_corners = [
        Vec3::new(-h.x, -h.y, -h.z),
        Vec3::new(h.x, -h.y, -h.z),
        Vec3::new(h.x, -h.y, h.z),
        Vec3::new(-h.x, -h.y, h.z),
        Vec3::new(-h.x, h.y, -h.z),
        Vec3::new(h.x, h.y, -h.z),
        Vec3::new(h.x, h.y, h.z),
        Vec3::new(-h.x, h.y, h.z),
    ];
    let base = vertices.len() as u32;
    for lc in local_corners {
        vertices.push(Vec3A::from(center + rotation * lc));
    }
    // Outward-facing CCW triangles (top face +Y normal).
    const BOX_TRIS: [[u32; 3]; 12] = [
        [4, 7, 6],
        [4, 6, 5],
        [0, 1, 2],
        [0, 2, 3],
        [1, 5, 6],
        [1, 6, 2],
        [0, 3, 7],
        [0, 7, 4],
        [3, 2, 6],
        [3, 6, 7],
        [0, 4, 5],
        [0, 5, 1],
    ];
    for [a, b, c] in BOX_TRIS {
        indices.push(UVec3::new(base + a, base + b, base + c));
    }
}

/// Bakes a single-clearance binary navigation map from `scene`'s static colliders using `rerecast` + `polyanya`.
pub fn bake_nav_map(scene: &SectorScene, scale: NavActorScale) -> Result<BakedNavMap, EngineError> {
    let preset = NavBakePreset::for_scale(scale);
    let mut trimesh = scene_colliders_to_trimesh(scene);
    let aabb = trimesh
        .compute_aabb()
        .ok_or_else(|| EngineError::Nav("scene produced an empty navmesh trimesh".to_string()))?;

    let config = ConfigBuilder {
        agent_radius: preset.agent_radius,
        agent_height: preset.agent_height,
        walkable_climb: preset.walkable_climb,
        walkable_slope_angle: preset.walkable_slope_deg.to_radians(),
        cell_size_fraction: preset.cell_size_fraction,
        cell_height_fraction: preset.cell_height_fraction,
        min_region_size: preset.min_region_size,
        merge_region_size: preset.merge_region_size,
        aabb,
        tiling: false,
        ..ConfigBuilder::default()
    }
    .build();

    trimesh.mark_walkable_triangles(config.walkable_slope_angle);

    let mut hf = HeightfieldBuilder {
        aabb: config.aabb,
        cell_size: config.cell_size,
        cell_height: config.cell_height,
    }
    .build()
    .map_err(|e| EngineError::Nav(format!("heightfield build failed: {e}")))?;

    hf.populate_from_trimesh(trimesh, config.walkable_height, config.walkable_climb)
        .map_err(|e| EngineError::Nav(format!("voxel rasterization failed: {e}")))?;
    hf.filter_low_hanging_walkable_obstacles(config.walkable_climb);
    hf.filter_ledge_spans(config.walkable_height, config.walkable_climb);
    hf.filter_walkable_low_height_spans(config.walkable_height);

    let mut compact = hf
        .into_compact(config.walkable_height, config.walkable_climb)
        .map_err(|e| EngineError::Nav(format!("compact heightfield failed: {e}")))?;
    compact.erode_walkable_area(config.walkable_radius);
    compact.build_distance_field();
    compact
        .build_regions(0, config.min_region_area, config.merge_region_area)
        .map_err(|e| EngineError::Nav(format!("region build failed: {e}")))?;

    let contours = compact.build_contours(
        config.max_simplification_error,
        config.max_edge_len,
        config.contour_flags,
    );
    let poly_mesh = contours
        .into_polygon_mesh(config.max_vertices_per_polygon)
        .map_err(|e| EngineError::Nav(format!("polygon mesh build failed: {e}")))?;
    let detail_mesh = DetailNavmesh::new(
        &poly_mesh,
        &compact,
        config.detail_sample_dist,
        config.detail_sample_max_error,
    )
    .map_err(|e| EngineError::Nav(format!("detail mesh build failed: {e}")))?;

    if poly_mesh.polygon_count() == 0 {
        return Err(EngineError::Nav(format!(
            "baked {} navmesh contained zero polygons",
            scale.label()
        )));
    }

    let mesh = build_polyanya_mesh(poly_mesh.clone(), detail_mesh.clone())?;
    Ok(BakedNavMap {
        scale,
        agent_radius: preset.agent_radius,
        agent_height: preset.agent_height,
        walkable_climb: preset.walkable_climb,
        walkable_slope_deg: preset.walkable_slope_deg,
        poly_mesh,
        detail_mesh,
        mesh,
    })
}

fn build_polyanya_mesh(
    poly: PolygonNavmesh,
    detail: DetailNavmesh,
) -> Result<polyanya::Mesh, EngineError> {
    let mut mesh = polyanya::Mesh::try_from(RecastFullMesh::new(poly, detail))
        .map_err(|e| EngineError::Nav(format!("polyanya mesh conversion failed: {e:?}")))?;
    mesh.bake();
    Ok(mesh)
}

fn write_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn write_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn write_vec3(out: &mut Vec<u8>, v: Vec3) {
    write_f32(out, v.x);
    write_f32(out, v.y);
    write_f32(out, v.z);
}

fn write_poly_mesh(out: &mut Vec<u8>, p: &PolygonNavmesh) {
    write_u32(out, p.vertices.len() as u32);
    for v in &p.vertices {
        write_u16(out, v.x);
        write_u16(out, v.y);
        write_u16(out, v.z);
    }
    write_u32(out, p.polygons.len() as u32);
    for &i in &p.polygons {
        write_u16(out, i);
    }
    write_u32(out, p.polygon_neighbors.len() as u32);
    for &n in &p.polygon_neighbors {
        write_u16(out, n);
    }
    write_u32(out, p.flags.len() as u32);
    for &f in &p.flags {
        write_u16(out, f);
    }
    write_u32(out, p.regions.len() as u32);
    for &r in &p.regions {
        write_u16(out, r.bits());
    }
    write_u32(out, p.areas.len() as u32);
    for &a in &p.areas {
        out.push(a.0);
    }
    write_u16(out, p.max_vertices_per_polygon);
    write_vec3(out, p.aabb.min);
    write_vec3(out, p.aabb.max);
    write_f32(out, p.cell_size);
    write_f32(out, p.cell_height);
    write_u16(out, p.border_size);
    write_f32(out, p.max_edge_error);
}

fn write_detail_mesh(out: &mut Vec<u8>, d: &DetailNavmesh) {
    write_u32(out, d.meshes.len() as u32);
    for m in &d.meshes {
        write_u32(out, m.base_vertex_index);
        write_u32(out, m.vertex_count);
        write_u32(out, m.base_triangle_index);
        write_u32(out, m.triangle_count);
    }
    write_u32(out, d.vertices.len() as u32);
    for &v in &d.vertices {
        write_vec3(out, v);
    }
    write_u32(out, d.triangles.len() as u32);
    for t in &d.triangles {
        out.extend_from_slice(t);
    }
    write_u32(out, d.triangle_flags.len() as u32);
    out.extend_from_slice(&d.triangle_flags);
}

struct ByteReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], EngineError> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.bytes.len())
            .ok_or_else(|| EngineError::Nav("unexpected EOF reading .nav file".to_string()))?;
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, EngineError> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16, EngineError> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, EngineError> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f32(&mut self) -> Result<f32, EngineError> {
        let b = self.read_bytes(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_vec3(&mut self) -> Result<Vec3, EngineError> {
        Ok(Vec3::new(self.read_f32()?, self.read_f32()?, self.read_f32()?))
    }

    fn read_len(&mut self, elem_size: usize) -> Result<usize, EngineError> {
        let n = self.read_u32()? as usize;
        let max_possible = (self.bytes.len().saturating_sub(self.pos)) / elem_size.max(1);
        if n > max_possible {
            return Err(EngineError::Nav("corrupt array length in .nav file".to_string()));
        }
        Ok(n)
    }
}

fn read_u16_vec(r: &mut ByteReader<'_>) -> Result<Vec<u16>, EngineError> {
    let count = r.read_len(2)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(r.read_u16()?);
    }
    Ok(out)
}

fn read_poly_mesh(r: &mut ByteReader<'_>) -> Result<PolygonNavmesh, EngineError> {
    let vertex_count = r.read_len(6)?;
    let mut vertices = Vec::with_capacity(vertex_count);
    for _ in 0..vertex_count {
        vertices.push(U16Vec3::new(r.read_u16()?, r.read_u16()?, r.read_u16()?));
    }
    let polygons = read_u16_vec(r)?;
    let polygon_neighbors = read_u16_vec(r)?;
    let flags = read_u16_vec(r)?;
    let regions = read_u16_vec(r)?.into_iter().map(RegionId::from).collect();
    let area_count = r.read_len(1)?;
    let areas = r.read_bytes(area_count)?.iter().map(|&b| AreaType(b)).collect();
    let max_vertices_per_polygon = r.read_u16()?;
    let min = r.read_vec3()?;
    let max = r.read_vec3()?;
    let cell_size = r.read_f32()?;
    let cell_height = r.read_f32()?;
    let border_size = r.read_u16()?;
    let max_edge_error = r.read_f32()?;
    Ok(PolygonNavmesh {
        vertices,
        polygons,
        polygon_neighbors,
        flags,
        regions,
        areas,
        max_vertices_per_polygon,
        aabb: Aabb3d { min, max },
        cell_size,
        cell_height,
        border_size,
        max_edge_error,
    })
}

fn read_detail_mesh(r: &mut ByteReader<'_>) -> Result<DetailNavmesh, EngineError> {
    let mesh_count = r.read_len(16)?;
    let mut meshes = Vec::with_capacity(mesh_count);
    for _ in 0..mesh_count {
        meshes.push(SubMesh {
            base_vertex_index: r.read_u32()?,
            vertex_count: r.read_u32()?,
            base_triangle_index: r.read_u32()?,
            triangle_count: r.read_u32()?,
        });
    }
    let vertex_count = r.read_len(12)?;
    let mut vertices = Vec::with_capacity(vertex_count);
    for _ in 0..vertex_count {
        vertices.push(r.read_vec3()?);
    }
    let triangle_count = r.read_len(3)?;
    let mut triangles = Vec::with_capacity(triangle_count);
    for _ in 0..triangle_count {
        let b = r.read_bytes(3)?;
        triangles.push([b[0], b[1], b[2]]);
    }
    let flag_count = r.read_len(1)?;
    let triangle_flags = r.read_bytes(flag_count)?.to_vec();
    Ok(DetailNavmesh {
        meshes,
        vertices,
        triangles,
        triangle_flags,
    })
}
