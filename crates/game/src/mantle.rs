//! Cut and folded Militia canvas. All pattern measurements are metres from
//! the neck bearing of the Gen II rig, facing -Z. This mesh is cosmetic.
use crate::combat_visuals::{
    DynamicMeshes,
    viewmodel::{BRASS, INK, LEATHER, Part},
};
use glam::{Quat, Vec3, vec3};
use orbital_rebellion_engine::{
    FrameCombatSnapshot, FrameModelKind, FrameRigDimensions, LimbSocket, SceneVertex,
};
use std::{f32::consts::PI, sync::OnceLock};

const CANVAS: u32 = 25;
const WIDTH: usize = 24;
const SHOULDER: usize = 14;
const DROP: usize = 22;
const ROWS: usize = SHOULDER + DROP + 1;
type Pattern = [[Vec3; WIDTH + 1]; ROWS];

// Simulate the warp and weft on a 7 x 12 lattice. Carry the fine creases
// and frayed edges of the cut pattern along with the neighboring knots.
const COLS: usize = WIDTH / 4 + 1;
const BANDS: usize = DROP / 2 + 1;
type Grid = [[Vec3; COLS]; BANDS];

#[derive(Default)]
pub(crate) struct Canvas {
    cloth: Option<Box<Cloth>>,
}

struct Cloth {
    neck: Vec3,
    rotation: Quat,
    last_time: f32,
    net: bool,
    position: Grid,
    velocity: Grid,
}

impl Cloth {
    fn step(&mut self, goal: &Grid, dt: f32) {
        let before = self.position;
        self.position[0] = goal[0];
        // Damped springs preserve the cut and wind response, but the free
        // hem retains its momentum when the shoulders turn or stop.
        let drag = (-dt * if self.net { 5.4 } else { 4.7 }).exp();
        for (j, row) in self.position.iter_mut().enumerate().skip(1) {
            let weight = j as f32 / (BANDS - 1) as f32;
            for (i, x) in row.iter_mut().enumerate() {
                let spring = (goal[j][i] - *x) * (142. - 107. * weight);
                *x += self.velocity[j][i] * (dt * drag) + (spring - Vec3::Y * 9.81) * dt * dt;
            }
        }
        // Constrain thread lengths. Root knots are pinned to the animated
        // pauldron and have zero inverse mass.
        let correction = |ab: Vec3, rest: Vec3| ab * (1. - rest.length() / ab.length().max(0.0001));
        for _ in 0..3 {
            for j in 1..BANDS {
                for i in 0..COLS {
                    let d = correction(
                        self.position[j][i] - self.position[j - 1][i],
                        goal[j][i] - goal[j - 1][i],
                    );
                    if j == 1 {
                        self.position[j][i] -= d;
                    } else {
                        self.position[j - 1][i] += 0.5 * d;
                        self.position[j][i] -= 0.5 * d;
                    }
                    if i > 0 {
                        let d = 0.45
                            * correction(
                                self.position[j][i] - self.position[j][i - 1],
                                goal[j][i] - goal[j][i - 1],
                            );
                        self.position[j][i - 1] += d;
                        self.position[j][i] -= d;
                    }
                    // Bound excursion even through a hitch or violent hit.
                    let leash = 0.04 + 0.93 * j as f32 / (BANDS - 1) as f32;
                    let offset = self.position[j][i] - goal[j][i];
                    self.position[j][i] = goal[j][i] + offset.clamp_length_max(leash);
                }
            }
        }
        for (j, row) in self.velocity.iter_mut().enumerate().skip(1) {
            for (i, velocity) in row.iter_mut().enumerate() {
                *velocity = ((self.position[j][i] - before[j][i]) / dt).clamp_length_max(16.);
            }
        }
    }
}

impl Canvas {
    fn drape(&mut self, rows: &mut Pattern, pose: &Drapery, time: f32, dt: f32) {
        let goal: Grid = std::array::from_fn(|j| {
            std::array::from_fn(|i| pose.neck + pose.rotation * rows[SHOULDER + j * 2][i * 4])
        });
        // Changing Sector or Chassis, or re-entering the chase camera,
        // must not pull the cloth from the last visible location.
        if self.cloth.as_ref().is_none_or(|cloth| {
            cloth.net != pose.net
                || (time - cloth.last_time).abs() > 0.2
                || cloth.neck.distance_squared(pose.neck) > 9.
                || cloth.rotation.angle_between(pose.rotation) > 1.38
        }) {
            self.cloth = Some(Box::new(Cloth {
                neck: pose.neck,
                rotation: pose.rotation,
                last_time: time,
                net: pose.net,
                position: goal,
                velocity: [[Vec3::ZERO; COLS]; BANDS],
            }));
            return;
        }
        let cloth = self.cloth.as_mut().unwrap();
        let dt = dt.clamp(0., 0.1);
        if dt > 0.00001 {
            let steps = (dt * 90.).ceil() as usize;
            let motion = pose.neck - cloth.neck;
            // Transmit part of the translation directly. This keeps a
            // dash from pulling several metres out of a two-metre net.
            for row in &mut cloth.position {
                for x in row {
                    *x += motion * 0.57;
                }
            }
            for _ in 0..steps {
                cloth.step(&goal, dt / steps as f32);
            }
        }
        cloth.neck = pose.neck;
        cloth.rotation = pose.rotation;
        cloth.last_time = time;
        let offset = |j: usize, i: usize| cloth.position[j][i] - goal[j][i];
        let inner = if pose.net { 1.004 } else { 0.827 };
        for (j, row) in rows.iter_mut().skip(SHOULDER).enumerate().skip(1) {
            let b = (j / 2).min(BANDS - 2);
            let v = j as f32 * 0.5 - b as f32;
            for (i, p) in row.iter_mut().enumerate() {
                let k = (i / 4).min(COLS - 2);
                let u = i as f32 * 0.25 - k as f32;
                let along = |b| offset(b, k).lerp(offset(b, k + 1), u);
                *p += pose.rotation.inverse() * along(b).lerp(along(b + 1), v);
                clear_armor(p, inner, j as f32 / DROP as f32);
            }
        }
    }
}

fn clear_armor(p: &mut Vec3, inner: f32, t: f32) {
    let clearance = (0.665 - (p.x.abs() - inner).max(0.) * 0.33).max(0.38);
    let follow = (t * 5.).min(1.);
    p.x = p.x.min(-inner * follow);
    p.z = p.z.max(clearance * follow);
}

// Project a loose paper pattern onto the actual armor at load time. Each
// cross section stores support distances around the shoulder, in neck space.
const RAYS: usize = 19;
type Envelope = [[f32; RAYS]; WIDTH + 1];
static FIT: [OnceLock<Envelope>; 8] = [const { OnceLock::new() }; 8];

fn axis(j: usize) -> Vec3 {
    let a = (j as f32 / (RAYS - 1) as f32 - 0.5) * PI;
    vec3(0., a.cos(), a.sin())
}

pub(crate) fn fit(kind: FrameModelKind, shoulder: &Part, torso: &Part) {
    if !matches!(
        kind,
        FrameModelKind::Minuteman | FrameModelKind::LonghunterRifleman
    ) {
        return;
    }
    FIT[kind as usize].get_or_init(|| {
        let dims = FrameRigDimensions::for_kind(kind);
        let mut envelope = [[f32::NEG_INFINITY; RAYS]; WIDTH + 1];
        for (vertices, pivot) in [
            (&shoulder.vertices, dims.left_pauldron),
            (&torso.vertices, Vec3::ZERO),
        ] {
            for v in vertices {
                let p = Vec3::from(v.position) + pivot - dims.neck;
                if p.x > -0.43 || p.y < -0.69 || p.y > 0.93 || p.z > 0.86 {
                    continue;
                }
                for (i, section) in envelope.iter_mut().enumerate() {
                    let x = -0.51 - 1.4 * i as f32 / WIDTH as f32;
                    let off = (x - p.x).abs();
                    if off > 0.22 {
                        continue;
                    }
                    for (j, d) in section.iter_mut().enumerate() {
                        *d = d.max(axis(j).dot(p) - 0.36 * off);
                    }
                }
            }
        }
        envelope
    });
}

#[derive(Clone, Copy)]
struct Mount {
    origin: Vec3,
    pivot: Vec3,
    swing: Quat,
    fit: Option<&'static Envelope>,
}

impl Mount {
    fn wrap(&self, mut p: Vec3, crease: f32) -> Vec3 {
        if let Some(profile) = self.fit {
            let x = ((-p.x - 0.51) / 1.4 * WIDTH as f32).clamp(0., WIDTH as f32);
            let i = (x as usize).min(WIDTH - 1);
            let mut gap = f32::NEG_INFINITY;
            let mut normal = Vec3::ZERO;
            for (j, (&a, &b)) in profile[i].iter().zip(&profile[i + 1]).enumerate() {
                if !a.is_finite() || !b.is_finite() {
                    continue;
                }
                let n = axis(j);
                let distance = n.dot(p) - (a + (b - a) * (x - i as f32));
                if distance > gap {
                    gap = distance;
                    normal = n;
                }
            }
            // Retain a seam allowance and shallow folds. The motion of
            // the arm only affects the cloth outside the collar pin.
            if gap.is_finite() {
                p += normal * (0.038 + crease * 0.22 - gap).clamp(-0.40, 0.21);
            }
        }
        let w = ((-p.x - 0.54) / 0.53).clamp(0., 1.);
        p.lerp(
            self.origin + self.swing * (p - self.pivot),
            w * w * (3. - 2. * w),
        )
    }
}

impl Canvas {
    /// The neck wrap survives a lost pauldron. The larger piece is fastened to
    /// the left shoulder cap and leaves with it, clear of the right weapon arm.
    pub fn append(
        &mut self,
        out: &mut DynamicMeshes,
        c: &FrameCombatSnapshot,
        time: f32,
        speed: f32,
        dt: f32,
    ) {
        let net = match c.kind {
            FrameModelKind::Minuteman => false,
            FrameModelKind::LonghunterRifleman => true,
            _ => {
                self.cloth = None;
                return;
            }
        };
        let rotation = c.tilt_rotation();
        let neck = c.position + rotation * FrameRigDimensions::for_kind(c.kind).neck;
        let pose = Drapery {
            neck,
            rotation,
            net,
        };
        pose.collar(out);
        if !c.limb(LimbSocket::LeftPauldron).severed {
            let phase = time + (c.frame_id % 41) as f32 * 0.727;
            let motion = if c.downed { 0.0 } else { speed.clamp(0., 20.) };
            let (pos, q) = crate::frame_visuals::pauldron_pose(c, true);
            let mount = Mount {
                origin: rotation.inverse() * (pos - neck),
                pivot: FrameRigDimensions::for_kind(c.kind).left_pauldron
                    - FrameRigDimensions::for_kind(c.kind).neck,
                swing: rotation.inverse() * q,
                fit: FIT[c.limb(LimbSocket::LeftPauldron).origin_kind as usize].get(),
            };
            pose.cape(out, phase, motion, Some(mount), self, dt);
        } else {
            self.cloth = None;
        }
        static FASTENER: OnceLock<Part> = OnceLock::new();
        FASTENER.get_or_init(fastener).place_on_buffers(
            &mut out.outlined_verts,
            &mut out.outlined_indices,
            neck + rotation * vec3(-0.548, 0.078, -0.883),
            rotation * Quat::from_rotation_y(0.14),
            0.001,
        );
    }
}

fn fastener() -> Part {
    // Mushroom pin through a leather reinforcement and brass retaining ring.
    let mut part = Part::default();
    let at = |z| vec3(0., 0., z);
    part.rod(at(168.), at(-12.), 115., LEATHER);
    part.taper(at(-12.), at(-29.), 101., 89., BRASS);
    part.rod(at(-29.), at(-32.), 69., INK);
    part.taper(at(-32.), at(-56.), 47., 30., BRASS);
    part.finish(false)
}

struct Drapery {
    neck: Vec3,
    rotation: Quat,
    net: bool,
}

impl Drapery {
    fn collar(&self, out: &mut DynamicMeshes) {
        // The inner fold wraps behind the jaw. The lower edge sags over the
        // breastplate, stopping above the Lantern Core's retaining ring.
        let rows: [[Vec3; 33]; 10] = std::array::from_fn(|row| {
            let t = row as f32 / 9.;
            std::array::from_fn(|col| {
                let angle = (col as f32 / 32. - 0.5) * 4.52;
                let (side, front) = angle.sin_cos();
                let wrinkle = (15.2 * t + 1.38 * side + 0.41 * (angle * 3.1).cos()).sin();
                let radius = 0.699 - 0.179 * t + 0.049 * wrinkle;
                let dip = front.max(0.).powi(2);
                vec3(
                    -side * radius,
                    0.122 + t * 0.264 - dip * (0.212 - t * 0.048)
                        + 0.057 * side * (1. - t)
                        + 0.028 * (side * 5. - 2. * t).sin(),
                    -0.267 - front * (radius + 0.048 * side),
                )
            })
        });
        self.patch(out, &rows, [0.092, 0.039], |_, _| true);
    }

    fn cape(
        &self,
        out: &mut DynamicMeshes,
        time: f32,
        speed: f32,
        mount: Option<Mount>,
        canvas: &mut Canvas,
        dt: f32,
    ) {
        let mut rows = [[Vec3::ZERO; WIDTH + 1]; ROWS];
        for i in 0..=WIDTH {
            let u = i as f32 / WIDTH as f32;
            let fold = (u * 23. + 0.74).sin() * 0.054 + (u * 38. - 0.2).cos() * 0.023;
            let fray = (i as f32 * 76.416).sin().abs();
            let hem = if self.net {
                0.19 * fray + 0.15 * (u * 29.).cos()
            } else {
                0.047 * fray
            };
            // Cross-sections through the front gather, shoulder crown and
            // rear fold. Vary the inner seam to clear the Longhunter's gear.
            let inner = if self.net { 1.004 } else { 0.827 };
            let edge = -inner - (1.74 - inner) * u;
            // A rounded cap on the Minuteman, a raked plate on the Longhunter.
            let curve = if self.net {
                0.
            } else {
                ((u - 0.53) * 2.).powi(2)
            };
            let rise = if self.net {
                0.406 + 0.211 * u
            } else {
                0.546 - 0.238 * curve
            };
            let front = 0.092 - u * (0.28 + u * 0.49) - hem;
            let wrap = if self.net { 0. } else { 0.31 * u.powi(4) };
            let cut = [
                vec3(-0.46 - 1.49 * u, front, -0.877 + 0.115 * u + wrap),
                vec3(
                    -0.517 - 1.43 * u,
                    front + (rise - front) * 0.53,
                    -0.833 + 0.082 * u + wrap * 0.91,
                ),
                vec3(-0.576 - 1.333 * u, rise - 0.159, -0.708 + wrap * 0.79),
                vec3(-0.627 - 1.254 * u, rise, -0.543 + wrap * 0.54),
                vec3(-0.656 - 1.203 * u, rise + 0.037, -0.121),
                vec3(-inner - (1.868 - inner) * u, rise + 0.018, 0.373),
                vec3(edge, rise - 0.084, 0.658),
                vec3(edge, rise - 0.238, 0.749),
            ];
            for (j, row) in rows.iter_mut().enumerate().take(SHOULDER) {
                let section = j / 2;
                let t = j as f32 / SHOULDER as f32;
                let mut p = cut[section].lerp(cut[section + 1], (j % 2) as f32 * 0.5);
                let fold_dir = vec3(0., (t * PI).sin(), 2. * t - 1.);
                let gather = (t * 31.42 - u * 3.95).sin();
                let wrinkle = (j as f32 * 1.889 + u * 4.2).sin() * 0.022;
                p += fold_dir * (fold * t + (1. - t) * 0.062 * gather + wrinkle);
                // Roll the selvedge down over the rim. The heavy canvas
                // should never stand out sideways like a rigid extension.
                let rim = u.powi(5);
                p.x += rim * 0.113;
                p.y -= rim * (0.12 + 0.19 * (t * PI).sin());
                row[i] = mount.map_or(p, |m| m.wrap(p, fold));
            }
            let mut p = cut[7] + Vec3::Z * fold;
            if let Some(m) = mount {
                p = m.wrap(p, fold);
            }
            rows[SHOULDER][i] = p;
            let length = if self.net { 2.29 } else { 3.32 }
                - hem
                - (u - 0.86).abs() * 0.95
                - (u * 14. + 0.7).sin() * 0.086;
            // Integrate the tangent down each warp thread. Increasing air
            // pressure lifts the hem without lengthening the cloth. Low
            // frequency gusts drive a second, shorter wave down the folds.
            for (j, row) in rows.iter_mut().skip(SHOULDER + 1).enumerate() {
                let t = (j + 1) as f32 / DROP as f32;
                let wave = 2.39 * time - 7.1 * t + 1.3 * u;
                let angle = 0.047
                    + speed * 0.033 * t.sqrt()
                    + (0.043 + 0.154 * t) * (wave + 0.66).sin()
                    + 0.089 * t * (wave * 2.36 + u * 6.71).sin()
                    + 0.053 * (u * 18.2 + 2.3 * t + time * 1.21).sin();
                let (lift, fall) = angle.sin_cos();
                let crosswind = 0.107 * (time * 1.73 - t * 4.1).sin() * t + 0.075 * u;
                let gravity = self.rotation.inverse() * Vec3::NEG_Y;
                let tangent =
                    (gravity * fall + vec3(crosswind, 0., lift)).normalize_or(Vec3::NEG_Y);
                p += tangent * (length / DROP as f32);
                // The backpack is narrow. Let the outer fold curl round
                // the armor instead of holding it all at backpack depth.
                clear_armor(&mut p, inner, t);
                if mount.is_none() {
                    p.z = p.z.max(0.657 + 0.087 * t);
                }
                row[i] = p;
            }
        }
        canvas.drape(&mut rows, self, time, dt);
        self.patch(out, &rows, [0.055, 0.158], |i, j| {
            if self.net {
                intact(i, j)
            } else {
                // Narrow splits in the trailing hem.
                !(j >= ROWS - 3 && i == 18 || j == ROWS - 2 && (i == 5 || i == 15))
            }
        });
    }

    fn patch<const H: usize, const W: usize>(
        &self,
        out: &mut DynamicMeshes,
        rows: &[[Vec3; W]; H],
        spacing: [f32; 2],
        keep: impl Fn(usize, usize) -> bool,
    ) {
        let base = out.outlined_verts.len() as u32;
        let albedo = if self.net {
            vec3(0.158, 0.149, 0.078)
        } else {
            vec3(0.159, 0.156, 0.085)
        };
        for (j, row) in rows.iter().enumerate() {
            for (i, point) in row.iter().enumerate() {
                let across = row[(i + 1).min(W - 1)] - row[i.saturating_sub(1)];
                let along = rows[(j + 1).min(H - 1)][i] - rows[j.saturating_sub(1)][i];
                let n = self.rotation * across.cross(along).normalize_or(Vec3::NEG_Z);
                let position = (self.neck + self.rotation * *point).to_array();
                // Reserve (0,0) for world-projected cloth on static scenery.
                let uv = [1. + i as f32 * spacing[0], 1. + j as f32 * spacing[1]];
                let margin = i.min(W - 1 - i).min(j.min(H - 1 - j));
                let weather = if margin == 0 {
                    0.39
                } else if margin == 1 {
                    1.18
                } else {
                    1.
                };
                let grain = (i as f32 * 35.14 + j as f32 * 17.82).sin();
                let shade = weather + grain * if self.net { 0.29 } else { 0.104 };
                let fabric = if !self.net && H == ROWS && j == ROWS - 3 {
                    vec3(0.24, 0.207, 0.116)
                } else {
                    albedo
                };
                // Duplicate opposite normals for the underside. Front and
                // back share positions and use opposite winding for culling.
                for (normal, value) in [(n, shade), (-n, shade * 0.61)] {
                    out.outlined_verts.push(SceneVertex {
                        position,
                        normal: normal.to_array(),
                        outline_normal: normal.to_array(),
                        color: (fabric * value).extend(1.).to_array(),
                        uv,
                        material_id: CANVAS,
                    });
                }
                if i + 1 < W && j + 1 < H && keep(i, j) {
                    let a = base + 2 * (j * W + i) as u32;
                    let b = a + 2;
                    let c = b + 2 * W as u32;
                    let d = a + 2 * W as u32;
                    out.outlined_indices.extend([
                        a,
                        b,
                        c,
                        a,
                        c,
                        d,
                        a + 1,
                        c + 1,
                        b + 1,
                        a + 1,
                        d + 1,
                        c + 1,
                    ]);
                }
            }
        }
    }
}

// The Longhunter's camouflage net is worn through and frayed at both
// ends. These holes cast shadows and reveal the actual armor underneath.
fn intact(i: usize, j: usize) -> bool {
    let edge = j.min(ROWS - 2 - j);
    if edge < (i * 13 % 5) / 3 || (edge < 2 && [4, 13, 20].contains(&i)) {
        return false;
    }
    let knot = (i + (j / 3) * 2) % 5;
    !(knot == 2 && j % 3 == 1 || (i * 13 + j * 7 + i * j) % 41 < 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbital_rebellion_engine::FrameTuning;
    #[test]
    fn hem_inherits_inertia_while_the_seam_holds_and_resets_on_teleport() {
        let mut canvas = Canvas::default();
        let mut pose = Drapery {
            neck: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            net: false,
        };
        let pattern: Pattern = std::array::from_fn(|j| {
            std::array::from_fn(|i| vec3(-1.1 - 0.03 * i as f32, -0.12 * j as f32, 0.8))
        });
        let mut rows = pattern;
        canvas.drape(&mut rows, &pose, 0., 1. / 60.);
        pose.neck.z = -0.46;
        canvas.drape(&mut rows, &pose, 1. / 60., 1. / 60.);
        assert_eq!(rows[SHOULDER], pattern[SHOULDER]);
        let hem = rows[ROWS - 1][WIDTH / 2];
        assert!(hem.z > 0.91, "{hem:?}");
        for i in 2..=120 {
            rows = pattern;
            canvas.drape(&mut rows, &pose, i as f32 / 60., 1. / 60.);
        }
        assert!((rows[ROWS - 1][WIDTH / 2].z - 0.8).abs() < 0.014);
        pose.neck.x = 18.;
        rows = pattern;
        canvas.drape(&mut rows, &pose, 2.01, 1. / 60.);
        assert_eq!(rows, pattern);
    }

    #[test]
    fn shoulder_follows_armor_but_the_collar_pin_is_body_fixed() {
        let mount = Mount {
            origin: vec3(-0.43, 0.11, -0.23),
            pivot: vec3(-0.19, 0.07, 0.),
            swing: Quat::from_rotation_x(0.47),
            fit: None,
        };
        let pin = vec3(-0.50, 0.2, -0.81);
        assert_eq!(mount.wrap(pin, 0.), pin);
        let outer = vec3(-1.38, 0.32, -0.3);
        let fitted = mount.wrap(outer, 0.);
        assert!(fitted.distance(outer) > 0.2);
        assert!(
            (mount.swing.inverse() * (fitted - mount.origin)).distance(outer - mount.pivot)
                < 0.0001
        );
    }

    #[test]
    fn pinned_shoulders_and_moving_hems_clear_the_backpack() {
        for net in [false, true] {
            let pattern = Drapery {
                neck: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                net,
            };
            let mut still = DynamicMeshes::default();
            let mut moving = DynamicMeshes::default();
            pattern.cape(&mut still, 0., 0., None, &mut Canvas::default(), 0.);
            pattern.cape(&mut moving, 1.76, 19.5, None, &mut Canvas::default(), 0.);
            let seam = 2 * (WIDTH + 1) * (SHOULDER + 1);
            assert_eq!(still.outlined_indices, moving.outlined_indices);
            for (idx, (a, b)) in still
                .outlined_verts
                .iter()
                .zip(&moving.outlined_verts)
                .enumerate()
            {
                if idx < seam {
                    assert_eq!(a.position, b.position);
                } else {
                    for point in [a.position, b.position] {
                        assert!(point[0] < -0.81 && point[2] > 0.65);
                    }
                }
                assert!(Vec3::from_array(b.normal).is_normalized());
            }
            let hem = 2 * ((ROWS - 1) * (WIDTH + 1) + WIDTH / 2);
            assert!(
                moving.outlined_verts[hem].position[2]
                    > still.outlined_verts[hem].position[2] + 0.4
            );
        }
    }

    #[test]
    fn losing_the_mount_detaches_the_cape_and_leaves_the_collar() {
        let mut out = DynamicMeshes::default();
        let mut c = FrameCombatSnapshot::new(
            1,
            FrameModelKind::Minuteman,
            Vec3::ZERO,
            0.,
            &FrameTuning::embedded_default(),
        );
        let mut canvas = Canvas::default();
        canvas.append(&mut out, &c, 0., 0., 0.);
        let intact = out.outlined_indices.len();
        out.clear();
        c.limb_mut(LimbSocket::LeftPauldron).severed = true;
        canvas.append(&mut out, &c, 0., 0., 0.);
        assert!(!out.outlined_indices.is_empty() && out.outlined_indices.len() < intact);
        out.clear();
        c.kind = FrameModelKind::Vanguard;
        canvas.append(&mut out, &c, 0., 0., 0.);
        assert!(out.outlined_indices.is_empty());
    }
}
