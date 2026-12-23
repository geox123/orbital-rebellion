"""Build the Orbital Rebellion colonial courtyard glTF scene in Blender 5.2."""

import math
import os
import sys

import bmesh
import bpy


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def make_material(name, rgba, roughness=0.75, metallic=0.0):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf is not None:
        bsdf.inputs["Base Color"].default_value = rgba
        bsdf.inputs["Roughness"].default_value = roughness
        bsdf.inputs["Metallic"].default_value = metallic
    return mat


def attach_collider_tag(obj, collider_kind):
    obj["collider"] = collider_kind


def add_box(name, location, size, material, collider_kind="cuboid", rotation=(0.0, 0.0, 0.0)):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=location, rotation=rotation)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    obj.data.materials.append(material)
    attach_collider_tag(obj, collider_kind)
    return obj


def add_octagonal_well(material_stone, material_water, material_timber):
    # Hollow octagonal stone well wall at origin: outer radius ~1.6m, height 1.1m
    outer_r = 1.65
    inner_r = 1.25
    height = 1.1
    sides = 8

    bm = bmesh.new()
    for i in range(sides):
        a0 = (i / sides) * math.tau + math.pi / sides
        a1 = ((i + 1) / sides) * math.tau + math.pi / sides
        ox0, oy0 = math.cos(a0) * outer_r, math.sin(a0) * outer_r
        ox1, oy1 = math.cos(a1) * outer_r, math.sin(a1) * outer_r
        ix0, iy0 = math.cos(a0) * inner_r, math.sin(a0) * inner_r
        ix1, iy1 = math.cos(a1) * inner_r, math.sin(a1) * inner_r

        # Blender is Z-up; glTF exporter converts +Z up -> +Y up.
        v_bo0 = bm.verts.new((ox0, oy0, 0.0))
        v_bo1 = bm.verts.new((ox1, oy1, 0.0))
        v_to0 = bm.verts.new((ox0, oy0, height))
        v_to1 = bm.verts.new((ox1, oy1, height))
        v_bi0 = bm.verts.new((ix0, iy0, 0.0))
        v_bi1 = bm.verts.new((ix1, iy1, 0.0))
        v_ti0 = bm.verts.new((ix0, iy0, height))
        v_ti1 = bm.verts.new((ix1, iy1, height))

        bm.faces.new((v_bo0, v_bo1, v_to1, v_to0))
        bm.faces.new((v_bi1, v_bi0, v_ti0, v_ti1))
        bm.faces.new((v_to0, v_to1, v_ti1, v_ti0))
        bm.faces.new((v_bi0, v_bi1, v_bo1, v_bo0))

    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)

    mesh = bpy.data.meshes.new("WellStoneMesh")
    bm.to_mesh(mesh)
    bm.free()

    well = bpy.data.objects.new("CourtyardWell", mesh)
    bpy.context.collection.objects.link(well)
    well.data.materials.append(material_stone)
    attach_collider_tag(well, "trimesh")

    # Recessed water disc inside the well
    bpy.ops.mesh.primitive_cylinder_add(vertices=8, radius=1.24, depth=0.08, location=(0.0, 0.0, 0.45))
    water = bpy.context.active_object
    water.name = "WellWater"
    water.rotation_euler = (0.0, 0.0, math.pi / 8.0)
    water.data.materials.append(material_water)
    attach_collider_tag(water, "none")

    # Timber posts and peaked roof canopy above the well (visual landmark)
    add_box("WellPostWest", (-1.42, 0.0, 1.95), (0.16, 0.16, 1.85), material_timber, "cuboid")
    add_box("WellPostEast", (1.42, 0.0, 1.95), (0.16, 0.16, 1.85), material_timber, "cuboid")
    add_box("WellBeam", (0.0, 0.0, 2.88), (3.15, 0.20, 0.18), material_timber, "cuboid")


def add_ramp(name, x_center, y_start, y_end, width, z_top, material):
    # Wedge ramp rising from z=0 at y_start to z=z_top at y_end (Blender Z-up)
    hw = width * 0.5
    bm = bmesh.new()
    v0 = bm.verts.new((x_center - hw, y_start, 0.0))
    v1 = bm.verts.new((x_center + hw, y_start, 0.0))
    v2 = bm.verts.new((x_center + hw, y_end, 0.0))
    v3 = bm.verts.new((x_center - hw, y_end, 0.0))
    v4 = bm.verts.new((x_center - hw, y_end, z_top))
    v5 = bm.verts.new((x_center + hw, y_end, z_top))

    bm.faces.new((v0, v3, v2, v1))  # bottom
    bm.faces.new((v0, v1, v5, v4))  # sloped top
    bm.faces.new((v3, v4, v5, v2))  # vertical back
    bm.faces.new((v0, v4, v3))      # left side
    bm.faces.new((v1, v2, v5))      # right side
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)

    mesh = bpy.data.meshes.new(name + "Mesh")
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    obj.data.materials.append(material)
    attach_collider_tag(obj, "trimesh")
    return obj


def add_grapple_anchor(name, location, kind):
    anchor = bpy.data.objects.new(name, None)
    anchor.empty_display_type = "SPHERE"
    anchor.empty_display_size = 0.25
    anchor.location = location
    anchor["grapple_anchor"] = kind
    bpy.context.collection.objects.link(anchor)
    return anchor


def add_target_dummy(name, location, max_health=100.0):
    dummy = bpy.data.objects.new(name, None)
    dummy.empty_display_type = "CUBE"
    dummy.empty_display_size = 0.45
    dummy.location = location
    dummy["target_dummy"] = "armored"
    dummy["max_health"] = float(max_health)
    bpy.context.collection.objects.link(dummy)
    return dummy


def add_weapon_pickup(name, location, weapon_tag):
    pickup = bpy.data.objects.new(name, None)
    pickup.empty_display_type = "PLAIN_AXES"
    pickup.empty_display_size = 0.35
    pickup.location = location
    pickup["weapon_pickup"] = weapon_tag
    bpy.context.collection.objects.link(pickup)
    return pickup


def add_frame_spawn(name, location, model_tag, rotation_z=0.0):
    frame = bpy.data.objects.new(name, None)
    frame.empty_display_type = "ARROWS"
    frame.empty_display_size = 0.85
    frame.location = location
    frame.rotation_euler = (0.0, 0.0, rotation_z)
    frame["frame_spawn"] = model_tag
    bpy.context.collection.objects.link(frame)
    return frame


def add_frame_weapon_pickup(name, location, weapon_tag):
    pickup = bpy.data.objects.new(name, None)
    pickup.empty_display_type = "PLAIN_AXES"
    pickup.empty_display_size = 0.55
    pickup.location = location
    pickup["frame_weapon_pickup"] = weapon_tag
    bpy.context.collection.objects.link(pickup)
    return pickup


def build_courtyard():
    clear_scene()

    # Palette tuned for Appalachian colonial slate, red brick, limestone, oak, and brass.
    mat_slate = make_material("SlateCobble", (0.28, 0.30, 0.32, 1.0), roughness=0.88)
    mat_brick = make_material("ColonialBrick", (0.50, 0.22, 0.16, 1.0), roughness=0.85)
    mat_trim = make_material("LimestoneTrim", (0.68, 0.65, 0.58, 1.0), roughness=0.82)
    mat_stone = make_material("DryStone", (0.44, 0.43, 0.39, 1.0), roughness=0.9)
    mat_oak = make_material("AgedOak", (0.37, 0.24, 0.14, 1.0), roughness=0.8)
    mat_crate = make_material("PineCrate", (0.52, 0.37, 0.20, 1.0), roughness=0.82)
    mat_water = make_material("WellWater", (0.14, 0.28, 0.36, 1.0), roughness=0.25)
    mat_iron = make_material("WroughtIron", (0.14, 0.15, 0.17, 1.0), roughness=0.55, metallic=0.65)
    mat_foliage = make_material("AutumnMaple", (0.66, 0.28, 0.11, 1.0), roughness=0.9)

    # Coordinate note:
    # Blender (x, y, z_up) exports to glTF (x, z_up, -y).
    # So Blender +Y becomes glTF -Z (north), Blender -Y becomes glTF +Z (south).

    # 40m x 40m slate courtyard floor, top face at z = 0.0
    add_box("CourtyardFloor", (0.0, 0.0, -0.25), (40.0, 40.0, 0.5), mat_slate, "cuboid")

    # Subtle raised flagstone walkway strip running north-south from spawn toward the well
    add_box("CenterWalkSouth", (0.0, -8.5, 0.02), (3.4, 11.0, 0.04), mat_trim, "cuboid")
    add_box("CenterWalkNorth", (0.0, 8.5, 0.02), (3.4, 11.0, 0.04), mat_trim, "cuboid")

    # Four 7.5m colonial brick perimeter walls centered so inner faces sit at +/-20.0m
    wall_h = 7.5
    wall_t = 1.0
    wall_z = wall_h * 0.5
    add_box("WallNorth", (0.0, 20.5, wall_z), (42.0, wall_t, wall_h), mat_brick, "cuboid")
    add_box("WallSouth", (0.0, -20.5, wall_z), (42.0, wall_t, wall_h), mat_brick, "cuboid")
    add_box("WallWest", (-20.5, 0.0, wall_z), (wall_t, 40.0, wall_h), mat_brick, "cuboid")
    add_box("WallEast", (20.5, 0.0, wall_z), (wall_t, 40.0, wall_h), mat_brick, "cuboid")

    # Limestone cap cornice around perimeter walls for crisp cel-shaded silhouettes
    cap_z = wall_h + 0.18
    add_box("CapNorth", (0.0, 20.5, cap_z), (42.4, 1.35, 0.36), mat_trim, "cuboid")
    add_box("CapSouth", (0.0, -20.5, cap_z), (42.4, 1.35, 0.36), mat_trim, "cuboid")
    add_box("CapWest", (-20.5, 0.0, cap_z), (1.35, 40.8, 0.36), mat_trim, "cuboid")
    add_box("CapEast", (20.5, 0.0, cap_z), (1.35, 40.8, 0.36), mat_trim, "cuboid")

    # North gate pillars framing the view toward the Crown Ring sky
    add_box("GatePillarWest", (-3.8, 19.6, 4.3), (1.5, 1.5, 8.6), mat_trim, "cuboid")
    add_box("GatePillarEast", (3.8, 19.6, 4.3), (1.5, 1.5, 8.6), mat_trim, "cuboid")
    add_box("GateLintel", (0.0, 19.6, 8.3), (9.2, 1.6, 0.7), mat_iron, "cuboid")

    # Central octagonal stone well (1.1m rim height)
    add_octagonal_well(mat_stone, mat_water, mat_oak)

    # Two 1.2m dry-stone cover walls flanking the well
    add_box("CoverWallWest", (-7.8, 2.5, 0.6), (4.8, 0.85, 1.2), mat_stone, "cuboid")
    add_box("CoverWallEast", (7.8, 2.5, 0.6), (4.8, 0.85, 1.2), mat_stone, "cuboid")
    add_box("CoverWallWestCap", (-7.8, 2.5, 1.26), (5.0, 1.0, 0.14), mat_trim, "cuboid")
    add_box("CoverWallEastCap", (7.8, 2.5, 1.26), (5.0, 1.0, 0.14), mat_trim, "cuboid")

    # Timber crates near both cover walls
    add_box("CrateWestA", (-9.8, 0.8, 0.5), (1.0, 1.0, 1.0), mat_crate, "cuboid")
    add_box("CrateWestB", (-8.6, 0.4, 0.38), (0.76, 0.76, 0.76), mat_crate, "cuboid")
    add_box("CrateEastA", (9.6, 0.9, 0.55), (1.1, 1.1, 1.1), mat_crate, "cuboid")
    add_box("CrateEastB", (9.6, 0.9, 1.48), (0.76, 0.76, 0.76), mat_crate, "cuboid")

    # 3.5m high oak balcony along the east courtyard side + sloped timber ramp
    # Deck occupies x=[13.0, 19.6], Blender y=[2.0, 12.0], top at z=3.5
    add_box("OakBalconyDeck", (16.3, 7.0, 3.32), (6.6, 10.0, 0.36), mat_oak, "cuboid")
    # Split west rail leaving a 2.8m open breach (Blender y=[5.6, 8.4], glTF z=[-8.4, -5.6]) for double-jump + mantle.
    add_box("BalconyRailWestSouth", (13.12, 3.8, 4.05), (0.20, 3.6, 0.95), mat_oak, "cuboid")
    add_box("BalconyRailWestNorth", (13.12, 10.2, 4.05), (0.20, 3.6, 0.95), mat_oak, "cuboid")
    add_box("BalconyRailNorth", (16.3, 11.88, 4.05), (6.6, 0.20, 0.95), mat_oak, "cuboid")
    for px in (13.3, 19.3):
        for py in (2.3, 7.0, 11.7):
            add_box(f"BalconyPost_{int(px)}_{int(py)}", (px, py, 1.57), (0.36, 0.36, 3.14), mat_oak, "cuboid")

    # Sloped ramp from floor (y=-5.0, z=0) up to balcony south edge (y=2.0, z=3.5)
    add_ramp("BalconyRamp", 14.6, -5.0, 2.0, 2.8, 3.5, mat_oak)

    # West Foundry Wall-Run Alley (opposite WallWest at x=-20.0 -> 5.1m wide canyon) + rooftop eave & chimney.
    add_box("FoundryAlleyWall", (-14.5, 8.0, 2.75), (0.8, 14.0, 5.5), mat_brick, "cuboid")
    add_box("FoundryAlleyCap", (-14.5, 8.0, 5.60), (1.05, 14.2, 0.22), mat_trim, "cuboid")
    add_box("FoundryRoofEave", (-17.25, 13.5, 5.32), (5.5, 3.4, 0.36), mat_oak, "cuboid")
    add_box("FoundryChimney", (-18.4, 14.4, 6.95), (1.4, 1.4, 3.1), mat_brick, "cuboid")
    add_box("FoundryChimneyCap", (-18.4, 14.4, 8.56), (1.65, 1.65, 0.16), mat_trim, "cuboid")

    # Inert 7m Tactical Frame Boarding Cradle (north-east courtyard pad) for grapple hatch testing.
    add_box("FrameCradleLegWest", (9.65, 14.2, 1.98), (0.80, 1.10, 3.96), mat_iron, "cuboid")
    add_box("FrameCradleLegEast", (11.35, 14.2, 1.98), (0.80, 1.10, 3.96), mat_iron, "cuboid")
    add_box("FrameHatchDeck", (10.5, 14.0, 4.10), (2.4, 2.2, 0.30), mat_trim, "cuboid")
    add_box("FrameTorsoBlock", (10.5, 14.8, 5.60), (2.2, 1.2, 2.70), mat_iron, "cuboid")

    # Grapple anchor empties (glTF maps Blender (x, y, z) -> (x, z, -y)).
    add_grapple_anchor("Anchor_FoundryRooftop", (-14.0, 12.2, 5.85), "rooftop")
    add_grapple_anchor("Anchor_FoundryChimney", (-18.4, 13.55, 8.75), "chimney")
    add_grapple_anchor("Anchor_OakBalcony", (13.0, 6.21, 3.70), "balcony")
    add_grapple_anchor("Anchor_FrameHatch", (10.5, 13.0, 4.45), "frame_hatch")

    # Armored courtyard target dummy spawns.
    add_target_dummy("TargetDummy_WellNorth", (0.0, 7.5, 0.0), 100.0)
    add_target_dummy("TargetDummy_WestCover", (-7.8, 6.0, 0.0), 120.0)
    add_target_dummy("TargetDummy_Balcony", (15.5, 7.0, 3.5), 100.0)

    # Dropped field weapon pickups flanking the south courtyard approach.
    add_weapon_pickup("Pickup_CrownCarbine", (-2.4, -8.5, 0.25), "crown_coil_carbine")
    add_weapon_pickup("Pickup_RailMusket", (2.4, -8.5, 0.25), "pilot_rail_musket")

    # Inert 7m Tactical Frame spawns framing the courtyard well at two-story scale.
    add_frame_spawn("FrameSpawn_Minuteman", (-5.5, -2.5, 0.0), "minuteman", 0.0)
    add_frame_spawn("FrameSpawn_RoyalDragoon", (5.5, 9.5, 0.0), "royal_dragoon", math.pi)

    # Dropped heavy Frame weapon pickup on the west courtyard flank.
    add_frame_weapon_pickup("FrameWeaponPickup_Autocannon", (-9.5, -4.5, 0.35), "crown_heavy_autocannon")

    # Corner autumn maple canopies outside/peeking above walls for warm Appalachian framing
    for idx, (tx, ty, tz, rad) in enumerate([
        (-16.5, 16.5, 6.2, 3.2),
        (16.5, 16.8, 6.8, 3.5),
        (-17.0, -14.0, 5.8, 2.8),
    ]):
        bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2, radius=rad, location=(tx, ty, tz))
        canopy = bpy.context.active_object
        canopy.name = f"MapleCanopy_{idx}"
        canopy.scale = (1.15, 1.0, 0.85)
        bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
        canopy.data.materials.append(mat_foliage)
        attach_collider_tag(canopy, "none")
        add_box(f"MapleTrunk_{idx}", (tx, ty, tz * 0.5), (0.55, 0.55, tz), mat_oak, "cuboid")

    # PilotSpawn empty at glTF (0.0, 0.05, 12.0) facing -Z (north).
    # Since glTF maps Blender (x, y, z) -> (x, z, -y), Blender position is (0.0, -12.0, 0.05).
    spawn = bpy.data.objects.new("PilotSpawn", None)
    spawn.empty_display_type = "ARROWS"
    spawn.location = (0.0, -12.0, 0.05)
    spawn["pilot_spawn"] = True
    bpy.context.collection.objects.link(spawn)

    # Select output path relative to this script
    repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
    out_dir = os.path.join(repo_root, "assets", "scenes")
    os.makedirs(out_dir, exist_ok=True)
    out_path = os.path.join(out_dir, "colonial_courtyard.glb")

    bpy.ops.export_scene.gltf(
        filepath=out_path,
        export_format="GLB",
        export_yup=True,
        export_apply=True,
        export_extras=True,
        export_normals=True,
        export_materials="EXPORT",
    )
    print(f"Exported courtyard GLB to {out_path}")


if __name__ == "__main__":
    build_courtyard()
    sys.exit(0)
