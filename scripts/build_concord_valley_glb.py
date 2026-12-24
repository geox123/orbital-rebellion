"""Build the Orbital Rebellion Concord Valley combined-arms Sector glTF scene in Blender 5.2."""

import math
import os
import sys

import bmesh
import bpy

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sector_art import PALETTE, Scenery, material


# Iron-oxide paint darkens along the damp edge of the span.
PALETTE.update({
    "timber_red_ochre": "7e4034",
    "timber_faded_ochre": "894c3f",
    "timber_oxblood": "66352f",
})


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def make_material(name, rgba, roughness=0.82, metallic=0.0):
    mat = bpy.data.materials.new(name=name)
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

    # The grid is already CCW from above. Recalculating a "closed" volume on this
    # open surface can turn the entire meadow inside out (black outline from above).
    bm.normal_update()
    mesh = bpy.data.meshes.new("ConcordTerrainMesh")
    bm.to_mesh(mesh)
    bm.free()
    for face in mesh.polygons:
        face.use_smooth = True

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


def bridge_cladding(art, bay):
    """One exterior truss bay. The structural wall is at Y=0, outside is -Y."""
    # Vary the projection and reveal of the sawn boards without drawing
    # from the stream that places the trees, stonework and riverbank.
    colors = ("timber_red_ochre", "timber_faded_ochre", "timber_red_ochre",
              "timber_oxblood", "timber_red_ochre")
    pitch = 4.14 / 14
    for j in range(14):
        n = j + 17 * bay
        x = (j - 6.5) * pitch
        toe = .634 + .018 * (n * 7 % 5)
        width = pitch - .016 - .004 * (n % 3)
        front = -.056 - .007 * (n * 3 % 4)
        tone = colors[(n * n + n // 3) % len(colors)]
        if n % 19 == 2:
            tone = "timber_pine"
        art.box(tone, x, front + .045, (toe + 5.69) / 2, width, .09, 5.69 - toe)
        # A few pale splits and torn paint along the exposed end grain.
        if n % 3 == 2:
            art.face("timber_heartwood", (x - .058, front - .009, toe),
                     (x + .021, front - .009, toe), (x - .011, front - .009, toe + .29 + .09 * (n % 4)))
        if j % 3 == 1:
            art.box("timber_oxblood", x - pitch / 2, -.072, 3.177, .055, .068, 5.017)

    # Dark, louvred storm vents high in the truss. The wall stays solid for cover.
    art.box("timber_whitewash", 0, -.112, 5.125, 2.381, .139, .886)
    art.panel("Tar", 0, -.194, 5.125, 2.213, .721)
    for k in range(5):
        h = 4.779 + k * .143
        art.face("timber_sage", (-1.103, -.264, h), (1.103, -.264, h),
                 (1.103, -.2, h + .1), (-1.103, -.2, h + .1))
    art.box("timber_whitewash", 0, -.225, 5.123, .089, .115, .759)
    art.box("timber_oak", 0, -.171, 4.711, 2.506, .267, .103)

    # Square-section oak diagonals with an iron fishplate over the lap.
    for s in (-1, 1):
        art.pole("timber_oak" if s > 0 else "timber_pine",
                 (-2.255 * s, -.169, .62), (2.255 * s, -.169, 5.72), .153, sides=4)
    art.box("Iron", 0, -.337, 3.17, .507, .109, .536)
    for a in (-.143, .143):
        for b in (-.149, .149):
            art.pole("Pewter", (a, -.385, 3.17 + b), (a, -.445, 3.17 + b), .053, .041)


def bridge_eaves(art):
    """Boxed cornice, exposed rafter tails and straps under the drip edge."""
    art.box("timber_heartwood", 0, -.537, 6.162, 20.873, .226, .463)
    art.box("timber_whitewash", 0, -.611, 6.31, 20.94, .132, .147)
    art.box("timber_pine", 0, -.588, 5.973, 20.87, .163, .094)
    for j in range(-12, 13):
        art.box("timber_oak", .825 * j, -.314, 5.849, .157, .539, .167)
    art.box("timber_heartwood", 0, -.144, .341, 19.838, .329, .238)
    art.box("timber_whitewash", 0, -.176, .649, 19.57, .291, .133)
    for i in range(-2, 3):
        u = i * 4.51
        art.box("timber_heartwood", u, -.157, 3.144, .293, .253, 5.23)
        for h in (.827, 5.501):
            art.box("Iron", u, -.293, h, .562, .169, .368)
            for dx in (-.146, .146):
                art.pole("Pewter", (u + dx, -.365, h), (u + dx, -.438, h), .059, .051)


def dress_bridge(art):
    # Local +Y runs along the road. Retain the 9.5 m clear opening between bridge walls.
    with art.local((-36, 0, 0), -math.pi / 2):
        with art.local((0, -10.54, 6.46)):
            # Keep even the gutter inside BridgeTrusses' 5.99 m lateral cut.
            art.gable(11.64, 21.08, 3.7, wall="siding_cream")
        for y in range(-9, 10, 3):
            art.box("timber_heartwood", 0, y, 5.86, 9.91, .34, .32)
            for x in (-4.44, 4.44):
                art.box("Iron", x, y, 5.86, .26, .38, .36)
        for i in range(-20, 21):
            art.box("timber_heartwood", 0, i * .475, .441, 9.44, .035, .016)
        for side in (-1, 1):
            x = side * 5
            with art.local((side * 5.25, 0, 0), side * math.pi / 2):
                bridge_eaves(art)
                for bay in range(4):
                    with art.local(((bay - 1.5) * 4.51, 0, 0)):
                        bridge_cladding(art, bay + (4 if side < 0 else 0))
            art.box("timber_whitewash", x, 0, .53, .77, 19.6, .23)
            art.box("timber_whitewash", x, 0, 5.79, .73, 19.72, .29)
            for i in range(-2, 3):
                art.box("timber_heartwood", x, i * 4.51, 3.22, .82, .39, 5.61)
                if i < 2:
                    a, b = i * 4.51, (i + 1) * 4.51
                    inner = x - side * .28
                    art.pole("timber_pine", (inner, a, .62), (inner, b, 5.72), .137, sides=4)
                    art.pole("timber_oak", (inner, b, .62), (inner, a, 5.72), .137, sides=4)
        for angle in (0, math.pi):
            with art.local((0, 0, 0), angle):
                art.box("timber_whitewash", 0, -10.34, 6.06, 11.67, .34, .35)
                art.box("timber_heartwood", 0, -10.51, 6.4, 11.71, .29, .18)
                art.box("timber_red_ochre", 0, -10.559, 6.127, 11.61, .16, .186)
                for i in range(-10, 11):
                    art.box("timber_whitewash", i * .491, -10.55, 6.262, .189, .172, .133)
                for s in (-1, 1):
                    art.box("timber_whitewash", s * 5, -9.24, 3.19, .91, .31, 5.56)
                    art.pole("timber_heartwood", (s * 5, -9.21, 4.24), (s * 3.3, -9.21, 5.99), .206, sides=4)
                    for z in (.72, 1.41, 4.2, 5.61):
                        art.box("Iron", s * 5, -9.29, z, .985, .36, .17)
                        for dx in (-.33, .33):
                            art.pole("Pewter", (s * 5 + dx, -9.47, z), (s * 5 + dx, -9.54, z), .058)
                    # Weathered abutment stones, copper light and road-edge stakes.
                    art.box("stone_wet", s * 5.07, -9.1, .28, 1.38, 1.96, 1.83)
                    art.box("stone_grout", s * 5.07, -9.1, 1.23, 1.54, 2.09, .17)
                    art.streetlamp(s * 6.07, -10.9)
                    for i in range(4):
                        art.box("stone_ashlar", s * (6.31 + i * .97), -8.47, .055, .948, 1.12, .82)
                        art.box("stone_grout", s * (6.31 + i * .97), -8.47, .47, .957, 1.23, .103)
                    for y in (-13.67, -16.51, -19.36):
                        art.pole("timber_oak", (s * 6.11, y, -.26), (s * 6.11, y, .71), .131, .11, 7)
                        art.pole("timber_whitewash", (s * 6.11, y, .58), (s * 6.11, y, .66), .119, sides=7)
                    art.banner(s * 4.96, -10.643, 6.28)
                    art.pole("timber_oak", (s * 5.82, -10.64, 6.46), (0, -10.64, 10.16), .097, sides=4)
                    for i in range(10):
                        u = 1.323 + .393 * i
                        h = 3.478 - .636 * u
                        art.box("timber_whitewash", s * u, -10.573, 6.521 + h / 2, .063, .094, h)
                art.pole("timber_heartwood", (0, -10.52, 7.91), (0, -10.66, 7.91), 1.12, sides=24)
                art.pole("timber_whitewash", (0, -10.65, 7.91), (0, -10.72, 7.91), 1.047, sides=24)
                art.pole("Iron", (0, -10.71, 7.91), (0, -10.77, 7.91), .91, sides=24)
                for i in range(-5, 6):
                    art.box("Pewter", 0, -10.81, 7.91 + .144 * i, 1.74 - .026 * i * i, .094, .069)
    art.flush("BridgeTrusses")
    for x in (-40.04, -31.96):
        for y in (-4.91, -2.5, 0., 2.5, 4.91):
            art.pole("timber_heartwood", (x,y,-1.5), (x,y,.04), .26, sides=9)
            art.pole("Iron", (x,y,-.2), (x,y,-.073), .29, sides=9)
        art.box("timber_oak", x,0,-.12,.81,10.57,.24)
    art.flush("TrestlePiles")


def dress_foundry(art):
    for x, y, w, bays in ((0, 12, 22, 7), (-7.5, -12, 7, 2), (7.5, -12, 7, 2)):
        with art.local((x, y, 0)):
            for side in (-1, 1):
                with art.local((0, -.5 * side, .16), 0 if side > 0 else math.pi):
                    art.facade(w, bays, door=bays == 7, shutters=False)
                    for s in (-1, 1):
                        art.banner(s * (w * .5 - .75), -.25, 7.37)
                art.box("brick_clay", (w * .5 - .25) * side, 0, 4.11, .65, 1.24, 8.16)
            art.box("stone_limestone", 0, 0, 7.96, w + .59, 1.55, .27)
            art.box("shingle_slate", 0, 0, 8.13, w + .81, 1.76, .14)
    art.flush("MillYard")
    for x in (-7.61, -3.74, 3.74, 7.61):
        art.pole("timber_heartwood", (x, 11.53, 1.06), (x, 6.51, 3.39), .216, sides=4)
        art.box("Iron", x, 8.24, 3.37, .29, 4.49, .25)
        art.box("Brass", x, 5.99, 3.45, .14, .08, .25)
    art.flush("BalconyBracing")
    for z in (1.02, 4.8, 8.2, 11.7, 12.54):
        art.box("Iron", 13.5, 9.5, z, 2.31, 2.31, .18)
    art.box("stone_limestone", 13.5, 9.5, 12.94, 2.53, 2.53, .3)
    art.box("Iron", 13.5, 9.5, 13.12, 1.72, 1.72, .13)
    # Keep the grab side of the chimney clear.
    for z in (2, 6, 10):
        art.box("Pewter", 14.71, 9.5, z, .28, .87, .26)
    for y in (9.28, 9.72):
        art.pole("Brass", (14.9, y, 0), (14.9, y, 12.41), .102, sides=8)
    art.flush("ChimneyIronwork")
    for x, y in ((-20, 12), (-20, -12), (24, 11.5), (24, -11.5)):
        for i in range(9):
            art.box("stone_grout" if i % 3 else "stone_ashlar", x - 2.9 + i * .724, y, 1.41, .7, 1.16, .107)
        art.streetlamp(x + 3.24, y)
        art.cask(x + .42, y + .89, 0)
        art.cask(x + 1.29, y + .94, 0)
    art.flush("GarrisonLights")


def dress_carrier(art):
    # Partial ceramic plating, dark cooling vanes and nested engine nozzles.
    with art.local((48, 0, 2.6), .18):
        for end in (-1, 1):
            with art.local((end * 9, 0, -end * .72), end * math.pi / 2):
                art.box("Iron", 0, 0, 0, 7.61, .61, 4.63)
                art.box("Brass", 0, -.32, 1.91, 7.64, .16, .14)
                for s in (-1, 1):
                    for j, (color, radius) in enumerate([("Pewter", 1.71), ("Tar", 1.48),
                                                          ("Brass", 1.19), ("Iron", 1.04),
                                                          ("light_flame", .82), ("Tar", .71)]):
                        x, y = s * 1.87, -.23 - .12 * j
                        art.pole(color, (x, y, 0), (x, y - .14, 0), radius, sides=12)
        for i in range(-3, 4):
            x = i * 2.21
            with art.local((x, 0, -.08 * x)):
                art.box("Pewter", 0, 0, 2.39, 2.14, 6.57, .29)
                art.box("Ivory", 0, 0, 2.59, 2.05, 6.1, .16)
                art.box("Carmine", 0, 0, 2.7, 2.14, 1.18, .09)
                for s in (-1, 1):
                    art.box("Iron", .99, s * 3.79, .02, .16, .28, 4.66)
                    art.box("Tar", 0, s * 3.76, 1.49, 1.56, .12, .68)
                    art.box("Brass", 0, s * 3.87, 1.86, 1.54, .117, .064)
                    for dx in (-.57, -.19, .19, .57):
                        art.box("Pewter", dx, s * 3.87, 1.46, .14, .14, .67)
    for x, y, z, angle, side in [(46, 8.2, 1.8, .25, 1), (50, -8.2, 1.5, -.22, -1)]:
        with art.local((x, y, z), angle):
            art.box("Carmine", 0, side * 2.47, .59, 10.89, .87, .16)
            art.box("Iron", 0, side * 3, .36, 10.91, .26, .69)
            for dx in (-4, -2, 0, 2, 4):
                art.box("Tar", dx, side * 3.17, .37, 1.21, .22, .36)
    art.flush("DropCarrierDebris")


def valley_woodland(art):
    # Author tagged trees at the exact transforms consumed by the headless scene loader.
    for obj in list(bpy.context.scene.objects):
        if "foliage_tree" not in obj:
            continue
        with art.local(obj.location, obj.rotation_euler.z):
            if obj["foliage_tree"] == "pine":
                art.pine(11.9 * obj["scale"])
            else:
                art.maple(10.95 * obj["scale"], detailed=abs(obj.location.y) < 39)
    art.flush("ValleyTreeLine", foliage=True)
    for side in (-1, 1):
        for i in range(42):
            x = art.rng.uniform(-116, 116)
            y = side * art.rng.uniform(48, 115)
            with art.local((x, y, terrain_height(x, y) - .5), art.rng.uniform(0, math.tau)):
                if i % 3 == 0:
                    art.pine(art.rng.uniform(11, 20), distant=abs(y) > 72)
                else:
                    art.maple(art.rng.uniform(8, 18))
        for y in (-20.5, 19, -24, 26, 22):
            x = side * art.rng.uniform(44, 85)
            with art.local((x, y, terrain_height(x, y) - .34)):
                if y > 20 or y < -22:
                    art.pine(15)
                else:
                    art.maple(12, detailed=True)
    art.woodland(140, 29, 124)
    art.ridges(188, 45)
    art.flush("AppalachianHills", foliage=True)


def distant_window(art, x, z, shutters=False):
    # Painted sashes have enough contrast to survive the haze at 60–140 m.
    art.panel("Ivory", x, -.039, z, 1.65, 2.45)
    art.panel("WarmGlass" if art.rng.random() < .093 else "Tar", x, -.063, z, 1.39, 2.17)
    art.panel("stone_limestone", x, -.081, z+.067, 1.42, .115)
    art.panel("stone_limestone", x, -.094, z-1.21, 1.873, .195)
    if shutters:
        for s in (-1,1):
            art.panel("timber_sage", x+s*1.13, -.056, z, .52, 2.406)


def hill_house(art, width, h, floors, gable_end, wall):
    # A deep stone foundation disappears into the valley slope below the
    # lowest row of windows. Roof pitch and ridge direction vary by lot.
    base = h - 3.74*floors
    art.box("stone_granite", 0, 5.5, base*.5-1, width+.19, 11.13, base+2)
    art.box(wall, 0, 5.5, (h+base)*.5, width, 11, h-base)
    art.box("timber_whitewash", 0, 5.5, h-.091, width+.42, 11.62, .23)
    art.panel("stone_grout", 0, -.112, h-3.73, width, .147)
    for j in range(5):
        art.box("stone_granite", 0, -.218-j*.381, (base-.203*j)*.5, 2.823, .388, base-.203*j)
    for s in (-1,1):
        art.panel("timber_whitewash", s*(width/2-.148), -.109, h-1.87*floors, .264, 3.74*floors)
        art.pole("Iron", (1.31*s,-.179,base+.9), (1.31*s,-1.927,base+.031), .058, sides=4)
        for y in (-.183,-1.833):
            art.box("Iron", 1.31*s, y, base+.448+.5*y, .108, .11, 1.024)
        with art.local((width*.5*s, 5.5, 0), math.pi*.5*s):
            for row in range(floors):
                for x in (-3.1, 0, 3.1):
                    art.panel("timber_whitewash", x, -.073, base + 2.02 + row*3.74, 1.43, 2.22)
                    art.panel("timber_blue", x, -.092, base + 2.02 + row*3.74, 1.19, 2.02)
    bays = 3 if gable_end else 5
    for row in range(floors):
        for j in range(bays):
            x = width*((j+.5)/bays-.5)
            if row == 0 and j == bays//2:
                art.panel("timber_blue", 0, -.134, base+1.45, 2.151, 2.91)
                art.panel("timber_whitewash", 0, -.179, base+2.94, 2.54, .228)
                art.face("stone_limestone", (-1.34,-.16,base+3), (1.34,-.16,base+3), (0,-.16,base+3.63))
            else:
                distant_window(art, x, base+2.02+3.74*row, shutters=wall.startswith("siding"))
    rise = art.rng.uniform(4.32,5.72)
    if gable_end:
        with art.local((0,-.41,h)):
            art.gable(width+.74, 11.82, rise, wall=wall)
            distant_window(art, 0, 1.69)
        art.chimney(.337*width, 3.61, h+.39)
    else:
        with art.local((width*.5+.368,5.5,h), math.pi*.5):
            art.gable(12.16, width+.736, rise, wall=wall)
        for i in (-1,0,1):
            with art.local((i*width*.311,.227,h+.443)):
                art.box("timber_sage", 0, 1.844, 1.281, 2.188, 3.688, 2.57)
                distant_window(art, 0, 1.294)
                with art.local((0,-.181,2.568)):
                    art.gable(2.51, 4.654, 1.091, wall="siding_cream")
        for s in (-1,1):
            art.chimney(width*.411*s, 5.31, h+rise-2.46)


def valley_village(art):
    # Rooflines seen from both approaches to the bridge. Keep every structure
    # beyond the terrain edge and leave a clear lot around each meetinghouse.
    palette = ("brick_mill", "siding_moss", "brick_clay", "siding_cream", "brick_rouge")
    for side in range(4):
        with art.local((0, 0, 0), side * math.pi / 2):
            for i in range(-3, 4):
                x = i*19.4 + art.rng.uniform(-1.48,1.48)
                if (side,i) in ((1,-1), (3,-1)):
                    with art.local((x,128,4.13)):
                        art.belfry()
                    with art.local((x,123,0)):
                        hill_house(art, 14.72, 13.15, 2, True, "siding_cream")
                    continue
                end = (i + side) % 3 == 0
                width = art.rng.uniform(11,13) if end else art.rng.uniform(15,17.4)
                h = art.rng.uniform(14.1,17.6)
                floors = 3 if (i+side)%4 == 2 else 2
                with art.local((x, art.rng.uniform(121.5,131), 0), art.rng.uniform(-.108,.108)):
                    hill_house(art, width, h, floors, end, palette[(i * 2 + side) % len(palette)])
    art.flush("ConcordTown")


def valley_road(art):
    for s in (-1, 1):
        for i in range(-78, 79, 3):
            if -47 <= i <= -25 or -18 <= i <= 18:
                continue
            # Ragged shoulder with a shallow fall from the slightly raised
            # dirt road onto the meadow. No vertical strip at the road edge.
            def verge(x):
                extend = .627 + .218*math.sin(x*3.6) + .176*math.sin(x*1.1)
                return ((x, 5.98*s, .081), (x, (6+extend)*s, -.031))
            for k in range(5):
                x = i - 1.5 + k*.6
                a,b = verge(x)
                c,d = verge(x+.6)
                art.face("dirt_road", *(a,c,d,b) if s>0 else (a,b,d,c))
            for _ in range(3):
                art.tuft(i+art.rng.uniform(-1.4,1.4), s*art.rng.uniform(6.15,6.9), 0, art.rng.uniform(.21,.38))
            art.leaves(i, s * art.rng.uniform(4.1, 5.27), .08, 14, 1.27)
            for _ in range(3):
                x = i + art.rng.uniform(-1.45, 1.45)
                y = s * art.rng.uniform(4.18, 5.97)
                art.fieldstone(x, y, .068, art.rng.uniform(.048, .147))
            for j in range(4):
                y = s * art.rng.uniform(7, 21)
                x = i + art.rng.uniform(-1.27, 1.27)
                z = terrain_height(x,y)
                art.tuft(x, y, z, art.rng.uniform(.14,.39))
                if not j:
                    art.fieldstone(x+.165, y, z-.049, art.rng.uniform(.171,.428))
                    art.leaves(x,y,z,14,.841)
        for i in range(48):
            y = s * art.rng.uniform(6, 17)
            art.grasses(art.rng.choice([-30.5, -41.4]), y, -.23, 11)
        for i in range(4):
            art.leaves(art.rng.uniform(-13, 13), s * 10, .16, 24, 2)
    art.flush("RoadAndCreekBanks")
    for s in (-1, 1):
        for i in range(14):
            x = art.rng.uniform(-95, 95)
            y = s * art.rng.uniform(18.3, 24)
            for _ in range(3):
                px, py = x + art.rng.uniform(-1.18, 1.18), y + art.rng.uniform(-.63,.63)
                art.briar(px,py,terrain_height(px,py),art.rng.uniform(.32,.78))
    art.flush("ValleyUndergrowth")


def creek_banks(art):
    # The water surface is at -0.15 m. Keep boats against the banks outside
    # the bridge opening. Broken reeds and gravel soften the straight edges.
    for s in (-1, 1):
        with art.local((-36, 0, 0), math.pi if s < 0 else 0):
            art.box("timber_heartwood", 0, -5.74, .136, 20.1, .71, .442)
            art.box("timber_oak", 0, -5.76, .384, 20.17, .808, .094)
            for dx in (-6.8, -4.1, -1.35, 1.35, 4.1, 6.8):
                art.box("Iron", dx, -5.954, .163, .242, .468, .574)
            for dx in (-4.65, 4.65):
                art.pole("timber_heartwood", (dx, -5.8, -.7), (dx, -5.8, .572), .229, sides=8)
                art.pole("Iron", (dx, -5.8, .424), (dx, -5.8, .502), .239, sides=8)
                for i in range(5):
                    art.box("timber_oak", dx, -5.469, 1.71 + i * .67, .073, .24, .581)
            with art.local((2.89, -14.85, -.148), -1.23):
                art.boat(4.18, 1.42, .438)
            art.pole("timber_oak", (4.18, -11.69, -.52), (4.18, -11.69, .963), .086)
            art.pole("Straw", (4.18, -11.69, .723), (3.254, -12.237, .29), .018, sides=4)
            art.pole("Straw", (3.254, -12.237, .29), (2.28, -12.99, .359), .018, sides=4)
            for side in (-1, 1):
                for _ in range(76):
                    y = art.rng.uniform(-28, -6.67)
                    x = side * art.rng.uniform(4.43, 5.54)
                    scale = art.rng.uniform(.193, .682)
                    art.fieldstone(x, y, -.214, scale)
                    if art.rng.random() < .31:
                        art.grasses(x, y, -.21, 7)
                        for _ in range(3):
                            p = (x + art.rng.uniform(-.21, .21), y + art.rng.uniform(-.24, .24), -.21)
                            top = (p[0] + .042, p[1] - .027, art.rng.uniform(.27, .83))
                            art.pole("Moss", p, top, .018, .012, 3)
                            art.pole("Umber", top, (top[0], top[1], top[2] + .168), .024, .021, 4)
    art.flush("CreekMoorings")


def mill_details(art):
    # Shallow brick corbels, louvered roof vents, and an abandoned forge.
    for x, y, width in ((0, 12, 22), (-7.5, -12, 7), (7.5, -12, 7)):
        with art.local((x, y, 0)):
            for side in (-1, 1):
                with art.local((0, -.5 * side, .16), math.pi if side < 0 else 0):
                    art.ivy(width / 2 - 1.32, 7.12, 4.87)
                    art.ruined_window(3.14 if width > 10 else -1.75, 5.61)
                    if width > 10:
                        art.smith_sign(-5.1, 5.93)
                    with art.local((width * .237, -.021, 0)):
                        for _ in range(7):
                            art.shot_damage(art.rng.uniform(-.33, .38), art.rng.uniform(.71, 3.22), art.rng.uniform(.03, .114))
                        art.rubble_trail(2.6, 34)
        for dx in (-2.24, 2.24) if width < 10 else (-9.91, -4.63, 3.8, 9.5):
            with art.local((x + dx, y, 8.17)):
                art.box("timber_heartwood", 0, 0, .447, 1.22, 1.088, .93)
                for i in range(5):
                    art.box("Pewter", 0, 0, .112 + .163*i, 1.15, 1.114, .073)
                art.box("shingle_slate", 0, 0, .968, 1.465, 1.361, .132)
    for x, y in ((-20, 12), (-20, -12), (24, 11.5), (24, -11.5)):
        with art.local((x - 1.31, y - .82, 0), .073):
            art.sandbags(4, 3)
            art.rubble_trail(3.6, 29)
    with art.local((-19.33, -10.43, 0), 1.81):
        art.handcart()
    with art.local((-45.83, -8.08, 0), .024):
        art.sandbags(3, 3)
    with art.local((-46.3, 7.44, 0), -1.46):
        art.handcart()
    art.flush("AbandonedFreight")


def shattered_carrier(art):
    # Score the ceramic plates, retain one drive and wreck the other.
    with art.local((48, 0, 2.6), .18):
        for side in (-1, 1):
            with art.local((0, -3.858 * side, 0), math.pi if side < 0 else 0):
                for i in range(-3, 4):
                    x = 2.21 * i
                    for _ in range(8):
                        art.shot_damage(x + art.rng.uniform(-.67, .69), art.rng.uniform(-1.88, 1) - x * .08 * side,
                                        art.rng.uniform(.039, .136))
                    for dx in (-.74, .74):
                        art.box("Pewter", x+dx, 0, -1.31 - x*.08*side, .096, .147, 1.813)
        with art.local((-9, 0, .72), -math.pi * .5):
            for s in (-1, 1):
                for i in range(24):
                    a = math.tau * i / 24
                    end = art.rng.uniform(-1.278, -.45) if s < 0 else -.946
                    def rim(r, theta, y):
                        return (s * 1.87 + r * math.cos(theta), y, r * math.sin(theta))
                    art.pole("Iron", rim(1.48, a, -.275), rim(1.09, a + .148, end), .102, .061, 4)
                    art.pole("Pewter", rim(.238, a, -.86), rim(.649, a + .58, -.916), .042, .065, 4)
                art.pole("Pewter", (s*1.87, -.844, 0), (s*1.87, -1.28, 0), .317, .133, 10)
    for x, y in ((40, 3.83), (57.5, 4), (46, -10.8), (54, -7.6)):
        with art.local((x, y, .08 if abs(y) < 6 else 0)):
            art.rubble_trail(5.61, 55)
            for _ in range(13):
                with art.local((art.rng.uniform(-2, 2), art.rng.uniform(-1, 1), .017), art.rng.random()*math.tau):
                    art.pole(art.rng.choice(("Iron", "Pewter", "Ivory")), (-.271, 0, .017),
                             (.293, -.054, art.rng.uniform(.071, .41)), .104, .037, 4)
    art.flush("ScatteredNacelles")


def build_concord_valley():
    clear_scene()

    mat_grass = make_material("grass_meadow", (0.147, 0.151, 0.061, 1.0), roughness=0.94)
    mat_dirt = make_material("dirt_road", (0.174, 0.119, 0.085, 1.0), roughness=0.92)
    mat_brick = material("brick_mill")
    mat_timber = material("timber_oak")
    mat_slate = material("shingle_slate")
    mat_stone = material("stone_ashlar")
    mat_crown = make_material("CrownPorcelain", (0.86, 0.86, 0.84, 1.0), roughness=0.45, metallic=0.18)
    mat_crimson = make_material("CrownCrimson", (0.70, 0.14, 0.16, 1.0), roughness=0.55)
    mat_water = make_material("water_creek", (0.044, 0.13, 0.193, 1.0), roughness=0.22)

    # 1. Contoured valley terrain (240m x 240m) + creek ribbon + central dirt lane.
    add_terrain(mat_grass)
    add_box("ValleyCreek", (-36.0, 0.0, -0.20), (10.0, 220.0, 0.10), mat_water, "none")
    # Leave the creek bed exposed when the bridge deck gives way.
    add_box("MainDirtRoad", (27., 0., .04), (106., 12., .08), mat_dirt, "none")
    add_box("WestDirtRoad", (-63., 0., .04), (34., 12., .08), mat_dirt, "none")

    # 2. Objective [A]: Covered Timber Bridge (west, Blender x=-36, y=0 -> glTF x=-36, z=0)
    # Partition the span over the two banks and the water. The abutments
    # retain the ends after the inner trusses fail.
    for bay in range(3):
        x0 = -46 + bay * (20/3)
        x1 = x0 + 20/3
        for name, y, z, width, depth, height, finish in (
            ("BridgeDeck", 0., .22, 20., 10.5, .44, mat_timber),
            ("BridgeWallNorth", 5., 3.2, 18., .5, 5.6, mat_timber),
            ("BridgeWallSouth", -5., 3.2, 18., .5, 5.6, mat_timber),
            ("BridgeRoof", 0., 6.2, 20.6, 11.4, .6, mat_slate),
        ):
            left = x0 if bay else -36-width/2
            right = x1 if bay != 2 else -36+width/2
            add_box(name+str(bay), ((left+right)/2, y, z), (right-left, depth, height), finish)

    # 3. Objective [B]: Two-Story Brick Foundry Mill (center, x=0, y=0)
    mat_yard = make_material("cobble_yard", (0.216, 0.202, 0.189, 1.0))
    add_box("FoundryYardPad", (0.0, 0.0, 0.08), (34.0, 28.0, 0.16), mat_yard, "cuboid")
    for bay in range(5):
        add_box("FoundryNorthBay"+str(bay), ((bay-2)*4.4, 12., 4.), (4.4, 1., 8.), mat_brick)
    add_box("FoundrySouthWallWest", (-7.5, -12.0, 4.0), (7.0, 1.0, 8.0), mat_brick, "cuboid")
    add_box("FoundrySouthWallEast", (7.5, -12.0, 4.0), (7.0, 1.0, 8.0), mat_brick, "cuboid")
    # 1.8m-only second-story balcony + grapple chimney inside the mill yard
    add_box("FoundryBalcony", (0.0, 8.2, 3.55), (16.0, 4.2, 0.35), mat_timber, "cuboid")
    add_box("FoundryChimney", (13.5, 9.5, 6.5), (2.2, 2.2, 13.0), mat_brick, "cuboid")
    add_empty("Anchor_MillChimney", (13.5, 8.0, 12.6), {"grapple_anchor": "chimney"})
    add_empty("Anchor_MillBalcony", (0.0, 6.2, 3.75), {"grapple_anchor": "balcony"})

    # 4. Objective [C]: Crashed Crown Drop-Carrier (east, x=48, y=0)
    # Preserve the original collider identifier in the released Sector.
    add_box("CarrierHullMain", (48.0, 0.0, 2.6), (18.0, 7.5, 4.8), mat_crown, "cuboid", (0.0, 0.08, 0.18))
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

    scenery = Scenery(1781, dense_pines=True)
    dress_bridge(scenery)
    dress_foundry(scenery)
    dress_carrier(scenery)
    valley_woodland(scenery)
    valley_village(scenery)
    valley_road(scenery)
    creek_banks(scenery)
    mill_details(scenery)
    shattered_carrier(scenery)
    scenery.uplands(139, 38, 10)
    scenery.flush("ConcordBluffs")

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
