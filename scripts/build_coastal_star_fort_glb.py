import math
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


def add_box(name, loc, size, mat, collider=None, rotation_z=0.0):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=loc)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = size
    obj.rotation_euler = (0.0, 0.0, rotation_z)
    bpy.ops.object.transform_apply(scale=True, rotation=True)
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


def build_coastal_star_fort():
    clear_scene()
    mat_granite = make_mat("StormGranite", (0.28, 0.30, 0.33, 1.0))
    mat_parapet = make_mat("BastionParapet", (0.34, 0.35, 0.37, 1.0))
    mat_pedestal = make_mat("BastionPedestal", (0.40, 0.38, 0.34, 1.0))
    mat_timber = make_mat("CharredTimber", (0.20, 0.14, 0.10, 1.0))
    mat_ember = make_mat("BurningEmber", (0.98, 0.44, 0.12, 1.0))
    mat_sea = make_mat("StormSea", (0.06, 0.10, 0.16, 1.0))
    mat_rubble = make_mat("RubbleTrench", (0.26, 0.24, 0.23, 1.0))

    # Dark stormy Atlantic sea below the granite seawall
    add_box("StormAtlanticSea", (0.0, 0.0, -5.0), (260.0, 260.0, 0.5), mat_sea)

    # Wide walkable star-fort bastion terrace (120m x 120m core + wide diamond star wings)
    # Guarantees continuous connected polygons for both 1.8m Pilot and 7.0m Frame navmeshes.
    add_box("BastionMainTerrace", (0.0, 0.0, -0.5), (96.0, 96.0, 1.0), mat_granite, "cuboid")
    add_box(
        "BastionStarWing",
        (0.0, 0.0, -0.55),
        (92.0, 92.0, 1.0),
        mat_granite,
        "cuboid",
        rotation_z=math.pi * 0.25,
    )

    # Central bastion firing pedestal (where Knox plants the Prototype Frame for Last Shooting)
    add_box("CentralFiringPedestal", (0.0, 0.0, 0.08), (12.0, 12.0, 0.16), mat_pedestal, "cuboid")

    # Star-fort granite rampart parapets with wide embrasure gaps
    for i in range(4):
        angle = i * math.pi * 0.5
        px = math.sin(angle) * 44.0
        py = math.cos(angle) * 44.0
        add_box(
            f"RampartWall_{i}",
            (px, py, 2.0),
            (28.0, 3.0, 4.0),
            mat_parapet,
            "cuboid",
            rotation_z=-angle,
        )

    # Sunken rubble trench safety cover behind the pedestal (Blender Y=16.5 -> glTF Z=16.5)
    add_box("RubbleSafetyCoverL", (-4.5, 19.5, 1.0), (4.5, 2.2, 2.0), mat_rubble, "cuboid")
    add_box("RubbleSafetyCoverR", (4.5, 19.5, 1.0), (4.5, 2.2, 2.0), mat_rubble, "cuboid")

    # Burning watchtowers & ember braziers framing the storm-lit silhouette
    for tx, ty in [(-24.0, -24.0), (24.0, -24.0), (-26.0, 22.0), (26.0, 22.0)]:
        add_box(f"Watchtower_{int(tx)}_{int(ty)}", (tx, ty, 5.5), (3.4, 3.4, 11.0), mat_timber, "cuboid")
        add_box(f"TowerFire_{int(tx)}_{int(ty)}", (tx, ty, 11.4), (2.4, 2.4, 1.2), mat_ember)
    for bx, by in [(-14.0, -14.0), (14.0, -14.0), (-14.0, 12.0), (14.0, 12.0)]:
        add_box(f"EmberBrazier_{int(bx)}_{int(by)}", (bx, by, 1.0), (1.1, 1.1, 1.8), mat_ember)

    # Grapple anchors on the watchtowers
    for i, (ax, ay) in enumerate([(-22.0, -22.0), (22.0, -22.0), (-24.0, 20.0), (24.0, 20.0)]):
        add_empty(f"GrappleAnchor_{i}", (ax, ay, 8.8), {"grapple_anchor": "ledge"})

    # Pilot spawn facing north (-Z in glTF = -Y in Blender) toward the descending flagship assault
    add_empty("PilotSpawn", (0.0, 10.0, 0.2), {"pilot_spawn": True})

    # Story-exclusive Prototype Frame waiting at the central bastion firing pedestal
    add_empty("FrameSpawn_Prototype", (0.0, 0.0, 0.2), {"frame_spawn": "prototype"})

    # Crown drop-assault spawners along the northern ramparts
    for name, loc, unit in [
        ("CrownAssault_Vanguard", (-18.0, -32.0, 0.2), "vanguard"),
        ("CrownAssault_Aegis", (18.0, -32.0, 0.2), "aegis"),
        ("CrownAssault_Spectre", (-28.0, -16.0, 0.2), "spectre"),
        ("CrownAssault_Arbalest", (28.0, -16.0, 0.2), "arbalest"),
    ]:
        add_empty(name, loc, {"spawner": unit, "team": "crown"}, rotation_z=math.pi)

    for i in range(8):
        ix = -21.0 + i * 6.0
        add_empty(f"CrownInf_{i:02d}", (ix, -28.0, 0.2), {"spawner": "infantry", "team": "crown"}, rotation_z=math.pi)

    repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
    out_dir = os.path.join(repo_root, "assets", "scenes")
    os.makedirs(out_dir, exist_ok=True)
    out_path = os.path.join(out_dir, "coastal_star_fort.glb")

    bpy.ops.export_scene.gltf(
        filepath=out_path,
        export_format="GLB",
        export_yup=True,
        export_apply=True,
        export_extras=True,
        export_normals=True,
        export_materials="EXPORT",
    )
    print(f"Exported Coastal Star-Fort GLB to {out_path}")


if __name__ == "__main__":
    build_coastal_star_fort()
    sys.exit(0)
