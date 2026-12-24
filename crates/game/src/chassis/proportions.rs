//! Fit each production skin and its leg pivots together before splitting it
//! into rigid parts. Ground, crown, shoulder bearings and handheld sockets
//! stay at the same height. All lengths below are metres.
use crate::rig::Skin;
use glam::{Vec3, vec3};
use orbital_rebellion_engine::FrameModelKind;

#[derive(Clone, Copy)]
struct Fit {
    ankle: f32,
    knee: f32,
    hip: f32,
    stance: f32,
    boot: f32,
    shin: f32,
    chest: f32,
}

fn profile(kind: FrameModelKind) -> Fit {
    use FrameModelKind::*;
    // Preserve a light, narrower ankle on the two scouts. The breachers
    // get the widest track and the most mass below the knee.
    let [ankle, knee, hip, stance, boot, shin, chest] = match kind {
        Minuteman => [0.77, 2.55, 3.95, 1.98, 1.25, 1.16, 1.08],
        RangerCourier => [0.76, 2.58, 4.00, 1.91, 1.12, 1.08, 1.04],
        IronwallSapper => [0.84, 2.54, 3.91, 2.24, 1.17, 1.20, 1.07],
        LonghunterRifleman => [0.80, 2.56, 3.97, 2.07, 1.09, 1.12, 1.05],
        Vanguard => [0.77, 2.54, 3.94, 1.99, 1.22, 1.17, 1.10],
        Spectre => [0.74, 2.60, 4.03, 1.68, 1.12, 1.05, 1.00],
        Aegis => [0.83, 2.53, 3.93, 2.22, 1.15, 1.16, 1.07],
        Arbalest => [0.78, 2.57, 3.99, 2.03, 1.14, 1.12, 1.06],
        Prototype => unreachable!("only production skins are fitted"),
    };
    Fit {
        ankle,
        knee,
        hip,
        stance,
        boot,
        shin,
        chest,
    }
}

#[derive(Clone, Copy)]
struct Section {
    source: f32,
    target: f32,
    scale: Vec3,
    shift: Vec3,
}

impl Section {
    fn new(y: f32, target: f32, x: f32, z: f32) -> Self {
        Self {
            source: y,
            target,
            scale: vec3(x, 1., z),
            shift: Vec3::ZERO,
        }
    }
}

pub(super) fn fit(skin: &mut Skin, kind: FrameModelKind) {
    let f = profile(kind);
    let midpoint = |j: usize| (skin.bind[j] + skin.bind[j + 5]) * 0.5;
    let ankle = midpoint(20);
    let knee = midpoint(19);
    let hip = midpoint(18);
    let shift = (f.stance - (skin.bind[25].x - skin.bind[20].x)) * 0.5;
    // Enlarge each boot about its own bearing. Interpolate across the
    // shin flare and thigh, fading lateral displacement before the belt.
    let leg = |y, target, x, z, center: Vec3, half_width: f32, spread: f32| {
        let mut s = Section::new(y, target, x, z);
        s.shift = vec3(spread - half_width * (x - 1.), 0., center.z * (1. - z));
        s
    };
    let ankle_x = (skin.bind[25].x - skin.bind[20].x) * 0.5;
    let knee_x = (skin.bind[24].x - skin.bind[19].x) * 0.5;
    let sole = leg(0., 0., f.boot, 1.055, ankle, ankle_x, shift);
    let sections = [
        sole,
        Section {
            source: ankle.y,
            target: f.ankle,
            ..sole
        },
        leg(
            ankle.y + 0.54,
            f.ankle + 0.57,
            f.shin,
            1.12,
            ankle.lerp(knee, 0.3),
            ankle_x + (knee_x - ankle_x) * 0.3,
            shift * 0.85,
        ),
        leg(knee.y, f.knee, 1.055, 1.035, knee, knee_x, shift * 0.5),
        Section::new(hip.y, f.hip, 1.08, 1.045),
        Section::new(4.45, 4.54, 0.985, 1.00),
        Section::new(5.45, 5.45, f.chest, 1.055),
        Section::new(5.98, 5.98, 1. + (f.chest - 1.) * 0.64, 1.02),
        Section::new(6.32, 6.32, 1., 1.),
    ];
    let map = |p: Vec3, normal: Vec3| {
        if p.y >= 6.32 {
            return (p, normal);
        }
        let i = sections.partition_point(|s| s.source < p.y).max(1);
        let (a, b) = (sections[i - 1], sections[i]);
        let dy = b.source - a.source;
        let t = (p.y - a.source) / dy;
        let scale = a.scale.lerp(b.scale, t);
        let side = vec3(p.x.signum(), 0., 1.);
        let lateral = a.shift.lerp(b.shift, t) * side;
        let q = (p * scale + lateral).with_y(a.target + t * (b.target - a.target));
        // Inverse transpose of the local deformation, including shear
        // where the leg changes direction or the armor tapers.
        let slope = ((b.scale - a.scale) * p + (b.shift - a.shift) * side) / dy;
        let n = normal / scale;
        let n = n.with_y((n.y - n.dot(slope)) * dy / (b.target - a.target));
        (q, n.normalize_or(Vec3::Y))
    };
    for v in &mut skin.vertices {
        (v.position, v.normal) = map(v.position, v.normal);
    }
    for joint in &mut skin.bind {
        *joint = map(*joint, Vec3::Y).0;
    }
    if kind == FrameModelKind::Spectre {
        shape_spectre(skin);
    }
}

// Spectre has a higher waist, a swept transition to the hip bearings and
// a teardrop calf casing. Work in pelvis space because this export has a
// long flight pack behind the spine. Keep that pack and the wing tips rigid.
fn spectre(p: Vec3, pelvis: Vec3) -> Vec3 {
    let q = p - pelvis;
    let bump = |height: f32, half: f32| {
        let t = ((p.y - height).abs() / half).min(1.);
        1. - t * t * (3. - 2. * t)
    };
    let taper = |v: f32, a: f32, width: f32| {
        let t = ((v - a) / width).clamp(0., 1.);
        1. - t * t * (3. - 2. * t)
    };
    let body = taper(q.z, 0.26, 0.34) * taper(q.x.abs(), 0.69, 0.47);
    let waist = bump(4.64, 0.64);
    let hip = bump(3.92, 0.73);
    let ribs = bump(5.62, 0.69);
    let calf = bump(1.91, 0.63);
    let ankle = bump(1.03, 0.46);
    let knee = bump(2.63, 0.44);
    let leg = (q.x.signum() * 0.81, q.x.signum() * 0.66);
    let dx = body * q.x * (0.13 * hip - 0.22 * waist - 0.09 * ribs)
        + (q.x - leg.0) * (0.16 * calf - 0.10 * ankle)
        - (q.x - leg.1) * 0.09 * knee;
    let dz = body * q.z * (0.035 * hip - 0.115 * waist)
        + 0.048 * waist * body
        + 0.09 * calf * (q.z + 0.49);
    p + vec3(dx, 0., dz)
}

fn shape_spectre(skin: &mut Skin) {
    let pelvis = (skin.bind[18] + skin.bind[23]) * 0.5;
    let shape = |p| spectre(p, pelvis);
    for v in &mut skin.vertices {
        let p = v.position;
        let point = shape(p);
        let gradient = |axis| (shape(p + axis * 0.002) - point) * 500.;
        let x = gradient(Vec3::X);
        let y = gradient(Vec3::Y);
        let z = gradient(Vec3::Z);
        let n = v.normal;
        v.normal = (y.cross(z) * n.x + z.cross(x) * n.y + x.cross(y) * n.z).normalize_or(n);
        v.position = point;
    }
    for joint in &mut skin.bind {
        *joint = shape(*joint);
    }
}
