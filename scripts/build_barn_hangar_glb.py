import os
import sys
import bpy


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def make_mat(name, rgba):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf:
        bsdf.inputs["Base Color"].default_value = rgba
        bsdf.inputs["Roughness"].default_value = 0.85
    return mat


def add_box(name, loc, size, mat, collider=None):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=loc)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = size
    bpy.ops.object.transform_apply(scale=True)
    obj.data.materials.append(mat)
    if collider:
        obj["collider"] = collider
    return obj


def add_empty(name, loc, props, rotation_z=0.0):
    bpy.ops.object.empty_add(type="PLAIN_AXES", location=loc)
    obj = bpy.context.active_object
    obj.name = name
    obj.rotation_euler = (0.0, 0.0, rotation_z)
    for k, v in props.items():
        obj[k] = v
    return obj


def build_barn_hangar():
    clear_scene()
    mat_stone = make_mat("FoundryStone", (0.28, 0.27, 0.26, 1.0))
    mat_brick = make_mat("ColonialBrick", (0.46, 0.23, 0.17, 1.0))
    mat_timber = make_mat("HeavyOakTimber", (0.26, 0.18, 0.12, 1.0))
    mat_iron = make_mat("ForgeIron", (0.19, 0.21, 0.24, 1.0))
    mat_pad = make_mat("InspectionPad", (0.36, 0.33, 0.27, 1.0))
    mat_lantern = make_mat("ForgeLanternGlow", (0.98, 0.72, 0.30, 1.0))

    # Ground floor (32m x 28m)
    add_box("HangarFloor", (0.0, 0.0, -0.25), (32.0, 28.0, 0.5), mat_stone, "cuboid")
    # Raised central Chassis inspection turntable pad (0,0,0 in Y-up)
    add_box("ChassisPad", (0.0, 0.0, 0.10), (9.0, 9.0, 0.20), mat_pad, "cuboid")

    # Concealed brick perimeter walls (13m tall)
    add_box("WallNorth", (0.0, -14.0, 6.5), (32.0, 1.0, 13.0), mat_brick, "cuboid")
    add_box("WallSouth", (0.0, 14.0, 6.5), (32.0, 1.0, 13.0), mat_brick, "cuboid")
    add_box("WallWest", (-16.0, 0.0, 6.5), (1.0, 28.0, 13.0), mat_brick, "cuboid")
    add_box("WallEast", (16.0, 0.0, 6.5), (1.0, 28.0, 13.0), mat_brick, "cuboid")

    # Heavy oak support columns framing the central 7m bay
    for x in (-7.5, 7.5):
        for y in (-7.5, 7.5):
            add_box(f"TimberColumn_{int(x)}_{int(y)}", (x, y, 6.0), (0.85, 0.85, 12.0), mat_timber, "cuboid")

    # Overhead iron gantry rails & hoist beam spanning the Chassis bay
    add_box("GantryBeamNorth", (0.0, -5.8, 10.2), (16.5, 0.7, 0.9), mat_iron)
    add_box("GantryBeamSouth", (0.0, 5.8, 10.2), (16.5, 0.7, 0.9), mat_iron)
    add_box("GantryCrossBridge", (0.0, 0.0, 10.9), (2.2, 12.6, 0.65), mat_iron)
    # Hoist chains bracketing the 7m Chassis silhouette
    add_box("HoistCableWest", (-3.2, 0.0, 8.8), (0.14, 0.14, 3.8), mat_iron)
    add_box("HoistCableEast", (3.2, 0.0, 8.8), (0.14, 0.14, 3.8), mat_iron)

    # Side forge workbenches & stacked armor racks
    add_box("WorkbenchWest", (-11.5, -2.0, 0.9), (2.4, 8.0, 1.8), mat_timber, "cuboid")
    add_box("WorkbenchEast", (11.5, -2.0, 0.9), (2.4, 8.0, 1.8), mat_iron, "cuboid")

    # Warm colonial lantern braziers illuminating the foundry bay
    for lx, ly in [(-5.5, -5.5), (5.5, -5.5), (-5.5, 5.5), (5.5, 5.5)]:
        add_box(f"LanternBrazier_{int(lx)}_{int(ly)}", (lx, ly, 1.4), (0.55, 0.55, 0.7), mat_lantern)

    # Barn roof rafters (open center skylight strip so Crown Ring glints through shutters)
    add_box("RoofWest", (-9.0, 0.0, 12.8), (14.0, 28.0, 0.6), mat_timber)
    add_box("RoofEast", (9.0, 0.0, 12.8), (14.0, 28.0, 0.6), mat_timber)

    # Pilot spawn on south catwalk looking straight north at the 7m Chassis on the pad
    add_empty("PilotSpawn", (0.0, 9.8, 0.2), {"pilot_spawn": True})
    # Central 7m Tactical Frame inspection mount facing south toward the Pilot camera
    add_empty("FrameSpawn_HangarChassis", (0.0, 0.0, 0.22), {"frame_spawn": "minuteman"}, rotation_z=3.1415926)

    repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
    out_dir = os.path.join(repo_root, "assets", "scenes")
    os.makedirs(out_dir, exist_ok=True)
    out_path = os.path.join(out_dir, "barn_hangar.glb")

    bpy.ops.export_scene.gltf(
        filepath=out_path,
        export_format="GLB",
        export_yup=True,
        export_apply=True,
        export_extras=True,
        export_normals=True,
        export_materials="EXPORT",
    )
    print(f"Exported Barn Hangar GLB to {out_path}")


if __name__ == "__main__":
    build_barn_hangar()
    sys.exit(0)
