"""Rebuild the Barn Hangar with blender --background --python scripts/build_barn_hangar_glb.py.

Blender coordinates in metres. The bay faces -Y (+Z in game). Keep large
colliders separate from the batched decorative meshes and their material slots.
"""

from math import cos, pi, sin, tau
from pathlib import Path

import bpy
from mathutils import Vector


def material(name, hex_rgb):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    rgb = [((int(hex_rgb[i:i+2], 16) / 255 + 0.055) / 1.055) ** 2.4 for i in (0, 2, 4)]
    mat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*rgb, 1)
    return mat


class Assembly:
    """A single editable Blender mesh per architectural assembly."""

    def __init__(self):
        self.vertices = []
        self.faces = []
        self.materials = []

    def face(self, points, mat):
        i = len(self.vertices)
        self.vertices.extend(points)
        self.faces.append(tuple(range(i, len(self.vertices))))
        self.materials.append(mat)

    def span(self, a, b, mat):
        self.face(a[::-1], mat)
        self.face(b, mat)
        for i in range(len(a)):
            self.face([a[i-1], a[i], b[i], b[i-1]], mat)

    def box(self, p, size, mat):
        x, y, z = p
        dx, dy, dz = (v * 0.5 for v in size)
        self.span(*[[(x-dx, y-dy, h), (x+dx, y-dy, h), (x+dx, y+dy, h),
                     (x-dx, y+dy, h)] for h in (z-dz, z+dz)], mat)

    def beam(self, a, b, width, mat):
        a, b = Vector(a), Vector(b)
        r = (b - a).to_track_quat('Z', 'Y')
        offsets = [r @ Vector((x, y, 0)) * (width * 0.5)
                   for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        self.span([a + v for v in offsets], [b + v for v in offsets], mat)

    def tube(self, path, radius, mat, sides=6):
        """Sweep the same cross section along the wire without twisting."""
        points = [Vector(p) for p in path]
        up = (points[1] - points[0]).orthogonal()
        previous = None
        for i, point in enumerate(points):
            axis = (points[min(i+1, len(points)-1)] - points[max(i-1, 0)]).normalized()
            right = axis.cross(up).normalized()
            up = right.cross(axis)
            rim = [point + (up*cos(j*tau/sides) + right*sin(j*tau/sides))*radius
                   for j in range(sides)]
            if previous is not None:
                for j in range(sides):
                    self.face([previous[j-1], previous[j], rim[j], rim[j-1]], mat)
            previous = rim

    def drum(self, x, y, z, r, height, mat, top=None, n=12):
        rings = [[(x + radius*cos(i*tau/n), y + radius*sin(i*tau/n), h)
                  for i in range(n)] for radius, h in ((r, z), (top or r, z+height))]
        self.span(*rings, mat)

    def export(self, name, collider=False):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(self.vertices, [], self.faces)
        slots = list(dict.fromkeys(self.materials))
        for mat in slots:
            mesh.materials.append(mat)
        for poly, mat in zip(mesh.polygons, self.materials):
            poly.material_index = slots.index(mat)
        obj = bpy.data.objects.new(name, mesh)
        bpy.context.collection.objects.link(obj)
        if collider:
            obj["collider"] = "cuboid"


def solid(name, p, size, mat):
    mesh = Assembly()
    mesh.box(p, size, mat)
    mesh.export(name, collider=True)


def spawn(name, loc, tag, value, yaw=0.0):
    obj = bpy.data.objects.new(name, None)
    bpy.context.collection.objects.link(obj)
    obj.location = loc
    obj.rotation_euler.z = yaw
    obj[tag] = value


def inspection_bay():
    solid("HangarFloor", (0, 0, -0.25), (32, 28, 0.50), stone)
    solid("ChassisPad", (0, 0, 0.10), (9, 9, 0.20), iron)
    m = Assembly()
    for i in range(-7, 8):
        m.box((i*2, 0, 0.004), (0.026, 27, 0.008), joint)
    for i in range(-6, 7):
        m.box((0, i*2, 0.005), (31, 0.026, 0.01), joint)
    # Split steel service deck, recessed wheel channels and safety paint.
    for i in range(-4, 5):
        m.box((0, i, 0.2), (8.90, 0.962, 0.024), pad)
    for side in (-1, 1):
        x = 2.1 * side
        for z, width, mat in ((0.215, 0.32, joint), (0.22, 0.095, steel)):
            m.box((x, 0, z), (width, 8.98, 0.008), mat)
        m.box((side*3.2, 0, 0.22), (0.12, 8.6, 0.012), paint)
        # Vented return channel and the grated iron footplate above it.
        for y in (-2.5, 0.0, 2.5):
            m.box((side*2.72, y, 0.215), (0.36, 2.04, 0.012), joint)
            for i in range(-8, 9):
                m.box((side*2.72, y+i*0.12, 0.225), (0.36, 0.055, 0.018), iron)
        for i in range(-4, 5):
            m.beam((side*3.6, i-0.27, 0.19), (side*4.04, i+0.17, 0.19), 0.092, paint)
            for s in (-1, 1):
                m.drum(x + s*0.28, i+0.31, 0.211, 0.055, 0.024, iron, n=6)
        for s in (-1, 1):
            m.box((x, 9*s, 0.012), (0.16, 9, 0.024), iron)
            m.box((3.2*side, 9*s, 0.01), (0.12, 9, 0.02), paint)
    m.export("Inspection deck")


def brick_arcade():
    solid("WallSouth", (0, -14, 6.5), (32, 1, 13), brick)
    solid("WallNorth", (0, 14, 6.5), (32, 1, 13), brick)
    m = Assembly()
    for s in (-1, 1):
        solid("SideWall", (16*s, 0, 6.5), (1, 28, 13), brick)
        for i in range(-2, 3):
            y = i * 5.4
            # Stone springers and a brick arch over each gallery opening.
            m.box((15.3*s, y, 5.05), (0.5, 4.85, 5.9), joint)
            m.box((15.3*s, y, 8.5), (0.47, 3.08, 1.09), joint)
            for j in range(16):
                a, b = pi*j/16, pi*(j+1)/16
                m.span(*[[(s*14.9+dx, y+r*cos(t), 6.92+r*sin(t))
                          for t, r in ((a, 2.3), (a, 2.75), (b, 2.75), (b, 2.3))]
                         for dx in (-0.32, 0.32)], stone if j in (7, 8) else brick)
        for i in range(-3, 3):
            y = i*5.4 + 2.7
            m.box((14.9*s, y, 3.45), (0.9, 0.8, 6.9), brick)
            m.box((14.9*s, y, 6.9), (1.04, 1.07, 0.3), stone)
        m.box((14.88*s, 0, 10.1), (1.05, 28, 0.38), timber)
    # Recessed carriage doors, copper-clad braces and a bank of fanlights.
    for sign in (-1, 1):
        y = sign * 13.45
        for x in (-12, -6, 0, 6, 12):
            m.box((x, y, 5.28), (5, 0.18, 10.56), joint)
            m.box((x, y-sign*0.14, 8.7), (4.65, 0.14, 3.32), glass)
            for i in range(-3, 4):
                m.box((x + i*0.575, y-sign*0.23, 8.7), (0.08, 0.13, 3.34), iron)
            for i in range(-2, 3):
                m.box((x, y-sign*0.25, 8.7+i*0.55), (4.74, 0.13, 0.076), iron)
            for i in range(-5, 5):
                m.box((x+(i+0.5)*0.48, y-sign*0.12, 3.37), (0.45, 0.1, 6.72),
                      timber if i % 3 else oak)
            for z in (0.44, 3.36, 6.28):
                m.box((x, y-sign*0.19, z), (4.8, 0.19, 0.24), oak)
            for s in (-1, 1):
                m.beam((x+s*2.2, y-sign*0.2, 0.5), (x, y-sign*0.2, 3.35), 0.23, oak)
                m.box((x+s*2.5, y-sign*0.15, 5.2), (0.3, 0.4, 10.4), timber)
        for z in (6.9, 10.6):
            m.box((0, y-sign*0.16, z), (31, 0.66, 0.32), stone)
    m.export("Brick galleries and carriage doors")


def watch_gallery(s):
    x = s*7.5
    m = Assembly()
    solid("Gallery", (x+1.2*s, 1, 3.6), (4.8, 19, 0.32), timber)
    for y in (-7.5, 0, 7.5):
        solid("TimberColumn", (x, y, 6), (0.85, 0.85, 12), timber)
        for z in (0.45, 3.3, 7.65, 10.5):
            m.box((x, y, z), (1.02, 1.02, 0.36), iron)
            for a in (-1, 1):
                m.box((x+a*0.28, y-0.52, z), (0.1, 0.045, 0.095), steel)
        m.beam((x, y, 7.75), (s*4.76, y, 10.62), 0.36, timber)
        m.beam((x, y, 8.2), (x, y+2.2, 10.8), 0.34, oak)
        m.beam((x, y, 1.8), (s*6.3, y, 3.4), 0.24, oak)
    for z, mat, width in ((3.5, iron, 0.28), (3.7, steel, 0.09),
                          (4.26, iron, 0.06), (4.85, copper, 0.09)):
        m.box((s*6.32, 1, z), (0.14, 19, width), mat)
    for i in range(-6, 9):
        m.box((s*6.32, 1.3*i, 4.18), (0.095, 0.095, 1.34), iron)
    for y in (-3.75, 3.75):
        for d in (-1, 1):
            m.beam((x, y, 10.7), (x, y+d*3.65, 7.8), 0.29, timber)
        # Brass steam lines in matching iron collars.
        for z in (5.84, 6.29):
            m.tube([(x,y-3.75,z), (x,y+3.75,z)], 0.125, copper, sides=12)
            for offset in (-2, 0, 2):
                m.box((x, y+offset, z), (0.32, 0.19, 0.34), iron)
        # Sagging power cables between posts, below the gallery.
        for h in (0.65, 0.93):
            m.tube([(s*6.33, y+t*3.75, 3.45-h*(1-t*t))
                    for t in (i/8 for i in range(-8, 9))], 0.031, joint)
    m.export("Gantry gallery")

    # Repair bays, tool chests and strapped crates.
    solid("Workbench", (s*11.5, 2, 0.85), (2.4, 8, 1.7), timber)
    m = Assembly()
    for x, y in ((5.5*s, 5.5), (9*s, -1.8), (5.9*s, 9.8)):
        solid("Tool chest", (x, y, 0.6), (2.32, 1.35, 1.2), iron)
        m.box((x, y, 1.23), (2.42, 1.4, 0.13), oak)
        for z in (0.28, 0.59, 0.90):
            m.box((x, y-0.68, z), (2.11, 0.07, 0.26), lacquer)
            m.box((x, y-0.74, z+0.05), (0.76, 0.08, 0.079), steel)
            m.box((x+0.79, y-0.724, z+0.025), (0.21, 0.03, 0.13), copper)
        for side in (-1, 1):
            m.box((x+side*1.085,y-0.69,0.6), (0.078,0.06,1.16), steel)
        for dx, dz in ((-0.58, 0.77), (0.46, 0.56)):
            m.box((x+dx, y, 1.28+dz/2), (0.9, 0.88, dz), timber)
            for a in (-1, 1):
                m.box((x+dx+a*0.32, y, 1.28+dz/2), (0.076, 0.91, dz+0.02), iron)
    m.export("Tooling and salvage")


def lamp(m, x, y, z):
    m.drum(x, y, z+0.36, 0.035, 10.72-z-0.36, iron, n=6)
    m.drum(x, y, z+0.25, 0.16, 0.28, iron)
    m.drum(x, y, z, 0.43, 0.31, copper, top=0.14)
    m.drum(x, y, z-0.065, 0.39, 0.066, glow)
    m.drum(x, y, z-0.12, 0.17, 0.1, glow)


def roof_and_rigging():
    m = Assembly()
    for i in range(-2, 3):
        m.box((i*0.74, 0, 12.4), (0.058, 28, 0.15), iron)
    for i in range(-9, 10):
        m.box((0, 1.5*i, 12.42), (4.2, 0.085, 0.14), iron)
    for s in (-1, 1):
        m.box((9*s, 0, 12.8), (14, 28, 0.6), timber)
        m.box((s*2.1, 0, 12.46), (0.35, 28, 0.51), oak)
        m.box((s*7.5, 0, 10.72), (0.48, 28, 0.54), iron)
    for y in range(-12, 13, 3):
        m.box((0, y, 12.12), (31, 0.29, 0.36), timber)
        if y % 6 == 0:
            m.box((0, y, 10.9), (30, 0.24, 0.28), iron)
            for i in range(-8, 8):
                m.beam((i*1.8, y, 10.9), ((i+0.5)*1.8, y, 12.1), 0.15, iron)
                m.beam(((i+1)*1.8, y, 10.9), ((i+0.5)*1.8, y, 12.1), 0.15, iron)
    for s in (-1, 1):
        x = s*3.4
        m.box((x, 0, 10.52), (0.15, 24, 0.36), iron)
        m.box((x, 0, 10.32), (0.45, 24, 0.11), steel)
        for y in (-1.5, 5, 10.5):
            lamp(m, x, y, 8.7)
        # Double winch, sheave block, suspended hook.
        m.box((x, 1, 10.05), (0.82, 1.18, 0.46), iron)
        m.drum(x-0.16, 1, 6.5, 0.039, 3.45, joint, n=6)
        for i in range(23):
            # Consecutive links alternate between the XZ and YZ planes.
            dx, dy = (0.047, 0) if i % 2 else (0, 0.047)
            m.tube([(x+0.16 + dx*cos(j*pi/4), 1 + dy*cos(j*pi/4),
                     6.65+i*0.148 + 0.101*sin(j*pi/4)) for j in range(9)], 0.018, iron, sides=4)
        m.box((x, 1, 6.41), (0.52, 0.37, 0.56), paint)
        m.box((x, 1, 6.46), (0.58, 0.42, 0.12), iron)
        for dx in (-0.16, 0.16):
            m.box((x+dx, 1.0, 6.41), (0.06, 0.43, 0.59), iron)
            m.box((x+dx, 0.776, 6.46), (0.047, 0.028, 0.047), steel)
        m.drum(x, 1, 5.97, 0.068, 0.19, iron)
        m.tube([(x,1,6.1)] + [(x + 0.159*(1+cos(a)), 1, 5.94 + 0.22*sin(a))
                 for a in (pi+i*pi/12 for i in range(15))], 0.047, steel)
        # Hooded forge lantern on each back tool chest.
        x, y = s*5.5, 5.5
        m.drum(x, y, 1.3, 0.178, 0.54, iron)
        m.drum(x, y, 1.83, 0.27, 0.12, copper)
        m.drum(x, y, 1.94, 0.208, 0.42, glow)
        m.drum(x, y, 2.36, 0.32, 0.21, copper, top=0.09)
        for i in range(4):
            m.drum(x+0.208*cos(i*pi/2), y+0.208*sin(i*pi/2), 1.92, 0.029, 0.46, iron, n=5)
    m.export("Foundry trusses, lamps and winches")


def service_rigs():
    m = Assembly()
    for s in (-1, 1):
        # The back service platforms allow the crew to reach a shoulder mount
        # from the gallery. Narrower, riveted steel replaces the oak framing.
        x, y = s*5.03, 7.25
        for a in (-1, 1):
            for b in (-1, 1):
                m.drum(x+a*1.22, y+b*0.91, 0.0, 0.064, 7.7, iron)
                for h in (0.27, 3.67, 6.14, 7.56):
                    m.drum(x+a*1.22, y+b*0.91, h, 0.105, 0.12, copper)
            m.beam((x-1.22, y+a*0.91, 6.1), (x+1.22, y+a*0.91, 3.61), 0.084, iron)
            m.beam((x+1.22, y+a*0.91, 6.1), (x-1.22, y+a*0.91, 3.61), 0.084, iron)
            m.beam((x-1.22, y+a*0.91, 3.61), (x+1.22, y+a*0.91, 0.15), 0.084, iron)
        for h in (3.60, 6.20):
            m.box((x,y,h), (2.65,2.08,0.185), iron)
            m.box((x,y,h+0.11), (2.69,2.1,0.05), oak)
        for h in (6.82, 7.6):
            m.box((x,y-0.91,h), (2.52,0.08,0.08), iron)
            m.box((x-1.22*s,y,h), (0.08,1.89,0.08), iron)
        for h in range(1, 22):
            m.box((x+0.92*s, 8.16, 0.28*h), (0.54,0.07,0.058), steel)
        m.drum(x+0.63*s, 8.16, 0, 0.04, 6.37, iron)
        # Field power distribution. Heavy flexible conduits drop from the
        # overhead rails, with separate leads trailing across the deck.
        for wire in range(3):
            x0 = x+wire*0.12
            m.tube([(x0*(1-t)+s*3.4*t, y-t*6.25, 7.59 + 2.81*t-(0.86+wire*0.36)*sin(pi*t))
                    for t in (j/18 for j in range(19))], 0.037, joint)
        for dx, height in ((0.0,1.12), (0.43,1.42), (0.87,1.09)):
            cx, cy = (3.48+dx)*s, 5.3
            m.drum(cx,cy,0,0.19,height,iron)
            m.drum(cx,cy,height,0.19,0.16,iron,top=0.085)
            m.drum(cx,cy,height+0.15,0.065,0.15,copper)
            m.drum(cx,cy,height-0.11,0.194,0.055,paint)
        for lead in range(2):
            path = [(3.47,5.3,1.34), (3.3,5.2,1.45), (3.18,5.08,1.41),
                    (3.16,4.8,1.12), (3.24,4.56,0.52), (3.38,4.22,0.31),
                    (3.43,3.76,0.275), (3.28,3.47,0.275), (3.0,3.32,0.275),
                    (2.55,3.27,0.275), (2.03,3.12,0.275), (1.54,2.86,0.275),
                    (1.31,2.51,0.275), (1.31,2.12,0.275)]
            m.tube([((x+lead*0.13)*s, y-lead*0.14, z) for x,y,z in path], 0.049, joint)
    m.export("Repair platforms and power conduits")


if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    stone = material("stone_FoundryFloor", "817766")
    brick = material("brick_Colonial", "955444")
    timber = material("timber_HeavyOak", "633d29")
    oak = material("timber_HoneyOak", "935c37")
    iron = material("metal_ForgeIron", "393a40")
    joint = material("Shadow", "201d1e")
    pad = material("metal_InspectionPad", "605b53")
    steel = material("metal_ForgedSteel", "99908a")
    copper = material("metal_Copper", "97623b")
    paint = material("metal_SafetyPaint", "d69a39")
    lacquer = material("metal_Lacquer", "673020")
    glow = material("light_ForgeLantern", "ffcf78")
    glass = material("ClerestoryGlass", "7091a0")

    inspection_bay()
    brick_arcade()
    watch_gallery(-1)
    watch_gallery(1)
    roof_and_rigging()
    service_rigs()
    spawn("PilotSpawn", (0, -9.8, 0.2), "pilot_spawn", True)
    spawn("FrameSpawn_HangarChassis", (0, 0, 0.22), "frame_spawn", "minuteman", pi)
    destination = Path(__file__).resolve().parents[1] / "assets" / "scenes" / "barn_hangar.glb"
    bpy.ops.export_scene.gltf(
        filepath=str(destination), export_format="GLB", export_yup=True, export_apply=True,
        export_extras=True, export_normals=True, export_materials="EXPORT",
    )
