use std::env;
use std::path::PathBuf;

use orbital_rebellion_engine::{DualScaleNavMaps, SectorScene};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut scene_path = PathBuf::from("assets/scenes/colonial_courtyard.glb");
    let mut out_dir = PathBuf::from("assets/nav");

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--scene" => {
                let Some(v) = args.next() else {
                    return Err("--scene requires a path argument".into());
                };
                scene_path = PathBuf::from(v);
            }
            "--out-dir" => {
                let Some(v) = args.next() else {
                    return Err("--out-dir requires a path argument".into());
                };
                out_dir = PathBuf::from(v);
            }
            other => return Err(format!("unknown flag: {other}").into()),
        }
    }

    let scene = SectorScene::load_glb(&scene_path)?;
    let maps = DualScaleNavMaps::bake_for_scene(&scene)?;

    let stem = scene_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("scene");
    let pilot_out = out_dir.join(format!("{stem}_pilot.nav"));
    let frame_out = out_dir.join(format!("{stem}_frame.nav"));

    let pilot_bytes = maps.pilot.save_file(&pilot_out)?;
    let frame_bytes = maps.frame.save_file(&frame_out)?;

    println!(
        "Baked Pilot (1.8m): {} polys -> {} ({pilot_bytes} bytes)",
        maps.pilot.polygon_count(),
        pilot_out.display(),
    );
    println!(
        "Baked Frame (7.0m): {} polys -> {} ({frame_bytes} bytes)",
        maps.frame.polygon_count(),
        frame_out.display(),
    );
    Ok(())
}
