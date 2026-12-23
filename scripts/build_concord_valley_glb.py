"""Build the Orbital Rebellion Concord Valley combined-arms Sector glTF scene in Blender 5.2."""

import math
import os
import sys

import bmesh
import bpy


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def make_material(name, rgba, roughness=0.82, metallic=0.0):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf is not None:
        bsdf.inputs["Base Color"].default_value = rgba
        bsdf.inputs["Roughness"].default_value = roughness
        bsdf.inputs["Metallic"].default_value = metallic
    return mat


def add_box(name, location, size, material, collider_kind="cuboid", rotation=(0.0, 0.0, 0.0)):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=location, rotation=rotation)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    obj.data.materials.append(material)
    obj["collider"] = collider_kind
    return obj


def terrain_height(x, y):
    """Gentle rolling Appalachian hollow: flat center lane, raised flanking ridges, shallow creek."""
    lane_mask = min(1.0, max(0.0, (abs(y) - 22.0) / 38.0))
    hills = (
        math.sin(x * 0.032) * math.cos(y * 0.028) * 6.5
        + math.sin(x * 0.075 + 1.1) * 1.6
    ) * lane_mask
    edge_rise = max(0.0, (math.hypot(x, y) - 92.0) * 0.22)
    creek = -0.55 * math.exp(-((x + 36.0) / 7.5) ** 2) * (1.0 - max(0.0, abs(y) - 70.0) / 50.0)
    return max(-0.8, hills + edge_rise + creek)


def add_terrain(material_grass):
    size = 240.0
    segs = 32
    half = size * 0.5
    step = size / segs

    bm = bmesh.new()
    grid = []
    for iy in range(segs + 1):
        row = []
        y = -half + iy * step
        for ix in range(segs + 1):
            x = -half + ix * step
            z = terrain_height(x, y)
            row.append(bm.verts.new((x, y, z)))
        grid.append(row)

    for iy in range(segs):
        for ix in range(segs):
            v00 = grid[iy][ix]
            v10 = grid[iy][ix + 1]
            v11 = grid[iy + 1][ix + 1]
            v01 = grid[iy + 1][ix]
            bm.faces.new((v00, v10, v11, v01))

    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new("ConcordTerrainMesh")
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new("ConcordValleyTerrain", mesh)
    bpy.context.collection.objects.link(obj)
    obj.data.materials.append(material_grass)
    obj["collider"] = "trimesh"
    return obj


def add_empty(name, location, props, rotation_z=0.0):
    e = bpy.data.objects.new(name, None)
    e.empty_display_type = "ARROWS"
    e.empty_display_size = 1.0
    e.location = location
    e.rotation_euler = (0.0, 0.0, rotation_z)
    for k, v in props.items():
        e[k] = v
    bpy.context.collection.objects.link(e)
    return e


def build_concord_valley():
    clear_scene()

    mat_grass = make_material("AutumnMeadow", (0.31, 0.34, 0.19, 1.0), roughness=0.94)
    mat_dirt = make_material("DirtRoad", (0.44, 0.34, 0.23, 1.0), roughness=0.92)
    mat_brick = make_material("FoundryBrick", (0.50, 0.22, 0.16, 1.0), roughness=0.86)
    mat_timber = make_material("BridgeTimber", (0.36, 0.23, 0.13, 1.0), roughness=0.85)
    mat_slate = make_material("MillSlate", (0.24, 0.26, 0.29, 1.0), roughness=0.80)
    mat_stone = make_material("DryStone", (0.46, 0.44, 0.40, 1.0), roughness=0.90)
    mat_crown = make_material("CrownPorcelain", (0.86, 0.86, 0.84, 1.0), roughness=0.45, metallic=0.18)
    mat_crimson = make_material("CrownCrimson", (0.70, 0.14, 0.16, 1.0), roughness=0.55)
    mat_water = make_material("CreekWater", (0.14, 0.30, 0.40, 1.0), roughness=0.22)

    # 1. Contoured valley terrain (240m x 240m) + creek ribbon + central dirt lane.
    add_terrain(mat_grass)
    add_box("ValleyCreek", (-36.0, 0.0, -0.20), (10.0, 220.0, 0.10), mat_water, "none")
    add_box("MainDirtRoad", (0.0, 0.0, 0.04), (160.0, 12.0, 0.08), mat_dirt, "none")

    # 2. Objective [A]: Covered Timber Bridge (west, Blender x=-36, y=0 -> glTF x=-36, z=0)
    add_box("BridgeDeck", (-36.0, 0.0, 0.22), (20.0, 10.5, 0.44), mat_timber, "cuboid")
    add_box("BridgeWallNorth", (-36.0, 5.0, 3.2), (18.0, 0.5, 5.6), mat_timber, "cuboid")
    add_box("BridgeWallSouth", (-36.0, -5.0, 3.2), (18.0, 0.5, 5.6), mat_timber, "cuboid")
    add_box("BridgeRoof", (-36.0, 0.0, 6.2), (20.6, 11.4, 0.6), mat_slate, "cuboid")

    # 3. Objective [B]: Two-Story Brick Foundry Mill (center, x=0, y=0)
    add_box("FoundryYardPad", (0.0, 0.0, 0.08), (34.0, 28.0, 0.16), mat_stone, "cuboid")
    add_box("FoundryNorthWall", (0.0, 12.0, 4.0), (22.0, 1.0, 8.0), mat_brick, "cuboid")
    add_box("FoundrySouthWallWest", (-7.5, -12.0, 4.0), (7.0, 1.0, 8.0), mat_brick, "cuboid")
    add_box("FoundrySouthWallEast", (7.5, -12.0, 4.0), (7.0, 1.0, 8.0), mat_brick, "cuboid")
    # 1.8m-only second-story balcony + grapple chimney inside the mill yard
    add_box("FoundryBalcony", (0.0, 8.2, 3.55), (16.0, 4.2, 0.35), mat_timber, "cuboid")
    add_box("FoundryChimney", (13.5, 9.5, 6.5), (2.2, 2.2, 13.0), mat_brick, "cuboid")
    add_empty("Anchor_MillChimney", (13.5, 8.0, 12.6), {"grapple_anchor": "chimney"})
    add_empty("Anchor_MillBalcony", (0.0, 6.2, 3.75), {"grapple_anchor": "balcony"})

    # 4. Objective [C]: Crashed Crown Drop-Carrier (east, x=48, y=0)
    add_box("CarrierFuselageMain", (48.0, 0.0, 2.6), (18.0, 7.5, 4.8), mat_crown, "cuboid", (0.0, 0.08, 0.18))
    add_box("CarrierStripe", (48.0, -3.8, 2.6), (17.2, 0.35, 1.4), mat_crimson, "none", (0.0, 0.08, 0.18))
    add_box("CarrierWingNorth", (46.0, 8.2, 1.8), (11.0, 6.0, 0.6), mat_crown, "cuboid", (0.12, 0.0, 0.25))
    add_box("CarrierWingSouth", (50.0, -8.2, 1.5), (11.0, 6.0, 0.6), mat_crown, "cuboid", (-0.12, 0.0, -0.22))

    # Flanking dry-stone cover walls across the valley
    for name, loc in [
        ("CoverWestA", (-20.0, 12.0, 0.7)),
        ("CoverWestB", (-20.0, -12.0, 0.7)),
        ("CoverEastA", (24.0, 11.5, 0.7)),
        ("CoverEastB", (24.0, -11.5, 0.7)),
    ]:
        add_box(name, loc, (6.5, 1.0, 1.4), mat_stone, "cuboid")

    # 5. Capture Zone empties (A, B, C)
    add_empty("CaptureZone_A", (-36.0, 0.0, 0.45), {"capture_zone": "A", "title": "COVERED BRIDGE", "radius": 18.0})
    add_empty("CaptureZone_B", (0.0, 0.0, 0.16), {"capture_zone": "B", "title": "FOUNDRY MILL", "radius": 20.0})
    add_empty("CaptureZone_C", (48.0, 0.0, 0.45), {"capture_zone": "C", "title": "CRASHED CARRIER", "radius": 18.0})

    # 6. Pilot spawn (Militia west base pad) facing east (+X -> yaw = -pi/2)
    add_empty("PilotSpawn", (-68.0, 0.0, 0.2), {"pilot_spawn": True}, rotation_z=-math.pi * 0.5)

    # 7. Abandoned boardable Chassis spawns near Militia base & Foundry courtyard
    add_empty("FrameSpawn_Minuteman", (-62.0, -4.5, 0.2), {"frame_spawn": "minuteman"}, rotation_z=-math.pi * 0.5)
    add_empty("FrameSpawn_Ironwall", (-62.0, 5.5, 0.2), {"frame_spawn": "ironwall_sapper"}, rotation_z=-math.pi * 0.5)

    # Field weapon pickups
    add_empty("Pickup_MilitiaRail", (-58.0, 0.0, 0.35), {"weapon_pickup": "pilot_rail_musket"})
    add_empty("FramePickup_Arbalest", (26.0, -4.0, 0.40), {"frame_weapon_pickup": "arbalest_linear_cannon"})

    # 8. Hero Tactical Frame AI spawners (3 Militia + 4 Crown = 7 active hero Frames)
    hero_spawners = [
        ("Spawner_MilitiaFrame_1", (-54.0, -14.0, 0.2), "militia", "ranger_courier", -math.pi * 0.5),
        ("Spawner_MilitiaFrame_2", (-52.0, 14.0, 0.2), "militia", "longhunter_rifleman", -math.pi * 0.5),
        ("Spawner_MilitiaFrame_3", (-48.0, 0.0, 0.2), "militia", "minuteman", -math.pi * 0.5),
        ("Spawner_CrownFrame_1", (68.0, -12.0, 0.2), "crown", "vanguard", math.pi * 0.5),
        ("Spawner_CrownFrame_2", (70.0, 12.0, 0.2), "crown", "spectre", math.pi * 0.5),
        ("Spawner_CrownFrame_3", (74.0, -4.0, 0.2), "crown", "aegis", math.pi * 0.5),
        ("Spawner_CrownFrame_4", (74.0, 6.0, 0.2), "crown", "arbalest", math.pi * 0.5),
    ]
    for name, loc, team, unit, rot in hero_spawners:
        add_empty(name, loc, {"spawner": unit, "team": team}, rotation_z=rot)

    # 9. Lightweight Infantry squad spawners (20 Militia + 20 Crown = 40 Infantry bots)
    for i in range(20):
        row = i // 5
        col = i % 5
        mx = -64.0 + row * 4.2
        my = -16.0 + col * 8.0
        add_empty(f"Spawner_MilitiaInf_{i:02d}", (mx, my, 0.2), {"spawner": "infantry", "team": "militia"}, rotation_z=-math.pi * 0.5)
        cx = 64.0 + row * 4.2
        cy = -16.0 + col * 8.0
        add_empty(f"Spawner_CrownInf_{i:02d}", (cx, cy, 0.2), {"spawner": "infantry", "team": "crown"}, rotation_z=math.pi * 0.5)

    # 10. Autumn Appalachian pine & maple foliage instances framing the valley ridges
    idx = 0
    for ring_y in (-34.0, -48.0, 34.0, 48.0):
        for tx in (-72.0, -52.0, -30.0, -10.0, 12.0, 32.0, 54.0, 74.0):
            kind = "maple" if (idx % 2 == 0) else "pine"
            jx = tx + math.sin(idx * 2.1) * 3.5
            jy = ring_y + math.cos(idx * 1.7) * 3.0
            scale = 0.85 + (idx % 4) * 0.14
            add_empty(
                f"Tree_{kind}_{idx:02d}",
                (jx, jy, terrain_height(jx, jy)),
                {"foliage_tree": kind, "scale": float(scale)},
                rotation_z=(idx * 0.73) % math.tau,
            )
            idx += 1

    repo_root = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
    out_dir = os.path.join(repo_root, "assets", "scenes")
    os.makedirs(out_dir, exist_ok=True)
    out_path = os.path.join(out_dir, "concord_valley.glb")

    bpy.ops.export_scene.gltf(
        filepath=out_path,
        export_format="GLB",
        export_yup=True,
        export_apply=True,
        export_extras=True,
        export_normals=True,
        export_materials="EXPORT",
    )
    print(f"Exported Concord Valley GLB to {out_path}")


if __name__ == "__main__":
    build_concord_valley()
    sys.exit(0)
