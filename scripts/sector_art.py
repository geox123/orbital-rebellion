"""Render-only Blender scenery. Coordinates are metres, Z up, facade fronts face -Y.

Run the individual build_*_glb.py scripts with Blender 5.2 --background --python.
Keep structural colliders and gameplay empties in those scripts. Group decoration by
landmark so it can be edited independently without affecting traversal or nav baking.
"""

import math
import random
from contextlib import contextmanager

import bpy
import bmesh
from mathutils import Matrix, Vector


# Swatches in sRGB. Surface prefixes select the corresponding shader finish.
PALETTE = {
    "brick_mill": "8e5a46", "brick_clay": "70453a", "brick_rouge": "793c33",
    "stone_grout": "897f71", "stone_ashlar": "766f66", "stone_limestone": "b3a692",
    "stone_granite": "5a6068", "stone_blue": "586370", "stone_wet": "46444a",
    "shingle_slate": "48515b", "shingle_lead": "62686e",
    "timber_oak": "674d3b", "timber_heartwood": "412d27", "timber_pine": "896042",
    "timber_whitewash": "c0b7a4", "timber_sage": "374441", "timber_blue": "24303b",
    "siding_cream": "b2a592", "siding_lime": "efece1", "timber_lime": "e3dfd2", "siding_clay": "92806c", "siding_moss": "837c6d",
    "Pewter": "545862", "Iron": "28292d", "Tar": "1a1b20", "Brass": "b6884e",
    "Ivory": "cbbca6", "Carmine": "763439", "Indigo": "27334a",
    "glass_upper": "455566", "glass_lower": "252e36", "glass_smoked": "313d49",
    "glass_lit_upper": "f5b367", "glass_lit_lower": "df9952",
    "glass_sash": "222a32", "glass_sky": "384453", "WarmGlass": "8b5234",
    "light_lamp": "ffbb55", "light_flame": "ff741d", "light_hot": "fff1b2",
    "Bark": "3d302b", "Fern": "6a643c", "Straw": "998155", "Moss": "605d36",
    "Amber": "9f6128", "Honey": "cc913b", "Sienna": "764027", "Copper": "ad5f28",
    "Maple": "943926", "Crimson": "592923", "Pine": "243230", "Spruce": "3d5142",
    "Beech": "736931", "Oak": "525531", "Hazel": "a48644",
    "Hollow": "34434b", "Ridge": "3c5260", "Summit": "54687e",
    "burlap_oat": "988368", "burlap_khaki": "817259", "burlap_hemp": "ac9777",
    "burlap_damp": "766753", "burlap_hem": "5c4e41", "burlap_sail": "c8bca5",
    "Ivy": "344125", "IvyTip": "657037", "IvyStem": "48482d", "Umber": "523c30",
    "Verdigris": "384544", "Char": "241e1b", "Spall": "aa8e73", "Foam": "99aeb1",
}


def material(name):
    swatch = name.removeprefix("leaves_").removeprefix("blades_")
    if name in {"Iron", "Pewter", "Brass"}:
        name = "metal_" + name
    if name == "Bark":
        name = "timber_Bark"
    existing = bpy.data.materials.get(name)
    if existing:
        return existing
    rgb = bytes.fromhex(PALETTE[swatch])
    rgba = tuple(((c / 255 + 0.055) / 1.055) ** 2.4 for c in rgb) + (1.0,)
    mat = bpy.data.materials.new(name)
    mat.diffuse_color = rgba
    mat.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = rgba
    return mat


class Scenery:
    def __init__(self, seed, *, dense_pines=False):
        self.rng = random.Random(seed)
        self.dense_pines = dense_pines
        self.transform = Matrix.Identity(4)
        self.points, self.faces, self.colors, self.slots = [], [], [], {}
        self.smooth_ranges = []

    @contextmanager
    def local(self, position, angle=0):
        saved = self.transform
        self.transform = saved @ Matrix.Translation(position) @ Matrix.Rotation(angle, 4, "Z")
        try:
            yield
        finally:
            self.transform = saved

    def flush(self, name, foliage=False):
        mesh = bpy.data.meshes.new(name)
        mesh.from_pydata(self.points, [], self.faces)
        for key in self.slots:
            if foliage and key not in ("Bark", "Hollow", "Ridge", "Summit"):
                key = "leaves_" + key
            mesh.materials.append(material(key))
        mesh.polygons.foreach_set("material_index", self.colors)
        for start, end in self.smooth_ranges:
            for i in range(start, end):
                mesh.polygons[i].use_smooth = True
        self.smooth_ranges.clear()
        # Split render faces exactly on load-bearing boundaries. These seams
        # pass through planks, banners and cornices as well as the main walls.
        planes = {
            "Cooperage": [(0,6.78), (0,11.22), (1,-10.3), (2,6.61)],
            "BridgeTrusses": [(0,-36-10/3), (0,-36+10/3)],
            "MillYard": [(0,(i-2.5)*4.4) for i in range(1,5)] + [(1,11.49),(0,12.31)],
            "AbandonedFreight": [(0,(i-2.5)*4.4) for i in range(1,5)],
        }
        if name in planes:
            work = bmesh.new()
            work.from_mesh(mesh)
            for axis, distance in planes[name]:
                normal = Vector((0.,0.,0.))
                normal[axis] = 1.
                bmesh.ops.bisect_plane(
                    work, geom=list(work.verts)+list(work.edges)+list(work.faces),
                    dist=.0001, plane_co=normal*distance, plane_no=normal,
                )
            work.to_mesh(mesh)
            work.free()
        mesh.update()
        obj = bpy.data.objects.new(name, mesh)
        obj["collider"] = "none"
        bpy.context.collection.objects.link(obj)
        self.points, self.faces, self.colors, self.slots = [], [], [], {}

    def face(self, color, *points):
        start = len(self.points)
        self.points.extend(self.transform @ Vector(p) for p in points)
        self.faces.append(tuple(range(start, start + len(points))))
        self.colors.append(self.slots.setdefault(color, len(self.slots)))

    def loft(self, color, rings):
        """Smooth continuous fabric with shared vertices along the folds."""
        start = len(self.faces)
        count = len(rings[0])
        for i, ring in enumerate(rings):
            base = len(self.points)
            self.points.extend(self.transform @ Vector(p) for p in ring)
            if i:
                for j in range(count):
                    u, v = base + j, base + (j + 1) % count
                    self.faces.append((u - count, v - count, v, u))
                    self.colors.append(self.slots.setdefault(color, len(self.slots)))
        self.smooth_ranges.append((start, len(self.faces)))
        self.face(color, *reversed(rings[0]))
        self.face(color, *rings[-1])

    def sack(self, length):
        """An uneven bag of loose fill with pinched ends and a sagging side seam."""
        rng = self.rng
        cloth = rng.choice(("burlap_oat", "burlap_khaki", "burlap_hemp", "burlap_damp"))
        half = length * .508
        h, depth = rng.uniform(.133, .154), rng.uniform(.194, .245)
        twist, sag = rng.uniform(-.24, .27), rng.uniform(-.046, .028)
        rings = []
        for t, fullness in ((-1, .15), (-.86, .75), (-.63, .94), (-.21, 1),
                            (.19, .98), (.58, .94), (.85, .78), (1, .12)):
            ring = []
            center = sag * (t*t - .35) + rng.uniform(-.009, .009)
            for j in range(10):
                a = j * math.tau / 10
                u, v = math.cos(a), math.sin(a)
                x = half * t + rng.uniform(-.009, .009)
                y = depth * u * (.35 + .65 * fullness) + .026 * t*t
                z = center + h * v * fullness * (1 + .36 * u*u) + twist * t * y
                ring.append((x, y, z + rng.uniform(-.014, .014)))
            rings.append(ring)
        self.loft(cloth, rings)
        for j in (0, 5):
            # Project the bound seam slightly clear of the cloth.
            for a, b in zip(rings, rings[1:]):
                edge = Vector((0, .004 if j == 0 else -.004, 0))
                v = Vector((0, 0, .0045))
                p, q = Vector(a[j]) + edge, Vector(b[j]) + edge
                if j == 0:
                    p, q = q, p
                self.face("burlap_hem", p-v, q-v, q+v, p+v)
        end = rings[-1]
        self.pole("burlap_hem", end[0], end[5], .014, sides=4)

    def sandbags(self, count, rows):
        """Stagger courses tightly against existing stone cover."""
        rng = self.rng
        for row in range(rows):
            n = count - row // 2 - (row % 2)
            for i in range(n):
                x = (i - (n - 1) * .5) * .804 + rng.uniform(-.055, .055)
                y = .047 * row + rng.uniform(-.09, .08)
                with self.local((x, y, .101 + .207 * row), rng.uniform(-.22, .22)):
                    self.sack(rng.uniform(.81, .92))

    def wheel(self):
        # Oak felloe under an iron tire. The axle runs along X.
        def section(angle, r, w):
            return (w, r * math.cos(angle), r * math.sin(angle))
        for i in range(24):
            a, b = i * math.tau / 24, (i + 1) * math.tau / 24
            wood = "timber_oak" if (i // 3) % 2 else "timber_heartwood"
            for radius, color, sign in ((.63, "Iron", 1), (.523, wood, -1)):
                w = .054 * sign
                self.face(color, section(a, radius, -w), section(b, radius, -w),
                          section(b, radius, w), section(a, radius, w))
            for s in (-1, 1):
                for inner, outer, color in ((.523, .61, wood), (.61, .63, "Iron")):
                    self.face(color, section(a*s, inner, s*.054), section(a*s, outer, s*.054),
                              section(b*s, outer, s*.054), section(b*s, inner, s*.054))
            if i % 2:
                self.pole("timber_oak", section(a, .09, 0), section(a, .54, 0), .042, .026, 5)
        self.pole("timber_heartwood", (-.13, 0, 0), (.13, 0, 0), .127, sides=12)
        self.pole("Iron", (.096, 0, 0), (.149, 0, 0), .132, sides=12)
        self.pole("Pewter", (.15, 0, 0), (.185, 0, 0), .059)

    def handcart(self):
        """A two-wheel freight cart with shafts pointing toward local -Y."""
        self.box("timber_heartwood", 0, 0, .63, 1.93, .174, .147)
        for i in range(-3, 4):
            self.box("timber_pine" if i % 3 else "timber_oak", .178 * i, 0, .762, .17, 1.91, .122)
        for s in (-1, 1):
            with self.local((s * .81, 0, .626), 0 if s > 0 else math.pi):
                self.wheel()
            self.pole("timber_oak", (s * .5, .97, .619), (s * .47, -2.27, .47), .089, .059, 4)
            self.pole("Iron", (s * .5, -.78, .62), (s * .53, -.87, .009), .052, .039, 5)
            self.box("Iron", s * .697, 0, .63, .099, .196, .161)
            for j in range(4):
                h = .891 + .135 * j
                self.box("timber_oak" if j != 1 else "timber_pine", s * .612, 0, h, .067, 1.937, .127)
                if s > 0 or j < 2:
                    self.box("timber_heartwood", 0, s * .911, h, 1.17, .073, .129)
            for t in (-1, 1):
                self.box("timber_heartwood", s * .661, t * .82, 1.08, .085, .116, .78)
                for z in (.87, 1.286):
                    self.box("Iron", s * .665, t * .82, z, .113, .137, .072)
                    self.pole("Pewter", (s * .72, t * .82, z), (s * .745, t * .82, z), .024)
        for i in range(4):
            with self.local((0, i * .395 - .59, .923), self.rng.uniform(-.17, .17)):
                self.sack(.96)
        with self.local((.17, .15, 1.115), 1.4):
            self.sack(.89)

    def boat(self, length, beam, height, deck=False):
        """Clinker planks with a rising sheer line, local X points to the bow."""
        stations = ((-1, .65), (-.76, .89), (-.47, 1), (-.08, 1),
                    (.27, .91), (.57, .68), (.83, .36), (1, .047))
        sections = []
        for t, breadth in stations:
            gunwale = height * (1 + t*t * .39 + t * .13)
            points = [(length * t / 2, beam * breadth * r * .5, gunwale * f)
                      for r, f in ((-1, 1), (-.93, .68), (-.81, .31), (-.47, -.21), (0, -.48),
                                   (.47, -.21), (.81, .31), (.93, .68), (1, 1))]
            sections.append(points)
        for a, b in zip(sections, sections[1:]):
            for i in range(8):
                finish = ("timber_blue", "timber_oak", "timber_heartwood", "Tar")[min(i, 7-i)]
                self.face(finish, a[i], a[i+1], b[i+1], b[i])
                if not deck and (i < 3 or i > 4):
                    self.face("timber_oak", b[i], b[i+1], a[i+1], a[i])
            for j in (0, 8):
                self.pole("timber_pine", a[j], b[j], height * .064, sides=5)
            if deck:
                self.face("timber_oak", a[0], b[0], b[8], a[8])
        self.face("timber_oak", *reversed(sections[0]))
        self.face("timber_oak", *sections[-1])
        if not deck:
            self.box("timber_heartwood", -.07 * length, 0, .069, length * .749, beam * .548, .078)
            for t in (-.315, -.062, .19):
                self.box("timber_pine", length * t, 0, height * .745, .242, beam * .839, .056)
            for s in (-1, 1):
                self.pole("timber_oak", (-1.25, .214*s, height*.87), (1.086, .12*s, height*.91), .031)
                self.box("timber_pine", -1.08, .211*s, height*.871, .553, .122, .036)

    def uplands(self, distance, height, count):
        """Sloping, wooded spurs with gorges between their staggered silhouettes."""
        rng = self.rng
        for i in range(count):
            with self.local((0, 0, 0), i * math.tau / count):
                d = distance * rng.uniform(1, 1.23)
                width = distance * 4.45 / count
                h = rng.uniform(.62, 1.11) * height
                rock = rng.choice(("Hollow", "Ridge", "stone_blue"))
                edge = []
                for j in range(-7, 8):
                    x = j * width / 7
                    y = d * rng.uniform(.967, 1.04)
                    z = h * (1 - (j / 7) ** 2 + rng.uniform(-.08, .069))
                    edge.append(Vector((x, y, z)))
                    if j % 2 or j == 0:
                        with self.local((x, y, z - .132 * h)):
                            self.pine(h * rng.uniform(.24, .51), distant=True)
                for p, q in zip(edge, edge[1:]):
                    a = Vector((p.x, p.y * .893, -3))
                    b = Vector((q.x, q.y * .893, -3))
                    self.face(rock, a, b, q, p)

    def broken_stone(self, x, y, z, size):
        """Sweepings of fractured brick, shale and lime mortar."""
        color = self.rng.choice(("stone_grout", "stone_ashlar", "brick_clay", "stone_wet"))
        a = self.rng.uniform(0, math.tau)
        p = Vector((x, y, z))
        u = Vector((math.cos(a), math.sin(a), 0)) * size
        v = Vector((-u.y, u.x, 0)) * self.rng.uniform(.35, .91)
        top = p + .28 * u + Vector((0, 0, size * self.rng.uniform(.22, .64)))
        ring = (p - u, p - v * .74, p + u, p + .64 * u + v, p - .63 * u + v * .68)
        for i in range(5):
            self.face(color, ring[i - 1], ring[i], top)

    def rubble_trail(self, length, count):
        for _ in range(count):
            x = self.rng.uniform(-length * .5, length * .5)
            d = self.rng.random() ** 2
            self.broken_stone(x, -.24 - d * 1.51, 0, self.rng.uniform(.033, .183) * (1 - .7 * d))
        for _ in range(count // 8):
            a = self.rng.uniform(-.58, .53)
            with self.local((self.rng.uniform(-length * .5, length * .5), self.rng.uniform(-1, -.1), .017), a):
                self.pole("timber_pine", (-.24, 0, 0), (.14, .04, 0), .032, .007, 4)

    def shot_damage(self, x, z, radius):
        """Small shell strikes on a flat wall with a chipped edge and radial cracks."""
        rng = self.rng
        center = Vector((x, 0, z))
        points = []
        for i in range(11):
            theta = i * math.tau / 11
            points.append(Vector((math.cos(theta), 0, math.sin(theta))) * radius * rng.uniform(.66, 1.22))
        for i, right in enumerate(points):
            left = points[i - 1]
            p, q = center + left, center + right
            self.face("Spall" if i % 3 else "Umber", p, q, center + right * .57, center + left * .57)
            self.face("Char", center, center + left * .57, center + right * .57)
            if i % 2:
                self.face("Char", p, center + left * rng.uniform(1.8, 3.5), p + .13 * right)

    def ivy(self, x, z, drop):
        """Sparse trailing runners against the masonry with folded, angular leaf blades."""
        rng = self.rng
        for i in range(6):
            start = Vector((x + (i - 2.5) * .157, -.13 - rng.random() * .042, z))
            length = drop * rng.uniform(.32, 1)
            for j in range(max(3, int(length / .18))):
                end = start + Vector((rng.uniform(-.092, .092), -.002, -.18))
                offset = Vector((.019, 0, 0))
                self.face("IvyStem", end - offset, end + offset, start + offset, start - offset)
                for sign in (-1, 1):
                    v = Vector((sign * rng.uniform(.09, .21), -.065, -.131))
                    w = Vector((.082, -.012, .075 * sign)) * rng.uniform(.58, 1.37)
                    base = end + Vector((.02 * sign, -.038, rng.uniform(-.078, .071)))
                    center, tip = base + v * .46, base + v
                    self.face("Ivy", base, center - w, tip)
                    self.face(rng.choice(("Ivy", "IvyTip", "IvyStem")), base, tip, center + w)
                start = end

    def box(self, color, x, y, z, w, d, h):
        a, b, c, e = x - w / 2, x + w / 2, y - d / 2, y + d / 2
        p = [(a, c, z - h / 2), (b, c, z - h / 2), (b, e, z - h / 2), (a, e, z - h / 2)]
        q = [(u, v, l + h) for u, v, l in p]
        self.face(color, *reversed(p))
        self.face(color, *q)
        for i in range(4):
            self.face(color, p[i - 1], p[i], q[i], q[i - 1])

    def panel(self, color, x, y, z, w, h):
        l, r = x - w / 2, x + w / 2
        t, b = z + h / 2, z - h / 2
        self.face(color, (l, y, b), (r, y, b), (r, y, t), (l, y, t))

    def pole(self, color, a, b, radius, tip=None, sides=6):
        axis = Vector(b) - Vector(a)
        rot = axis.to_track_quat("Z", "Y")
        radial = [rot @ Vector((math.cos(i * math.tau / sides), math.sin(i * math.tau / sides), 0))
                  for i in range(sides)]
        lo = [Vector(a) + v * radius for v in radial]
        if tip == 0:
            for i in range(sides):
                self.face(color, lo[i - 1], lo[i], b)
        else:
            hi = [Vector(b) + v * (tip or radius) for v in radial]
            for i in range(sides):
                self.face(color, lo[i - 1], lo[i], hi[i], hi[i - 1])
            self.face(color, *hi)

    def paint_index(self, x, z):
        # Stable across exports and independent of the scenery RNG stream.
        p = self.transform @ Vector((x, 0, z))
        return round(13 * p.x + 7 * p.y + 3 * p.z)

    def window(self, x, z, shutters=False, lit=False):
        """Six-over-six double hung sash, with a projecting lower rail and drip sill."""
        variation = self.paint_index(x, z)
        trim = "timber_whitewash" if variation % 5 else "stone_limestone"
        self.panel("timber_heartwood", x, -.026, z, 1.46, 2.14)
        self.panel(trim, x, -.038, z, 1.29, 2.04)
        upper = "glass_upper" if variation % 4 else "glass_smoked"
        for side, glass, y in ((1, "glass_lit_upper" if lit else upper, -.048),
                               (-1, "glass_lit_lower" if lit else "glass_lower", -.066)):
            mid = z + side * .47
            self.panel(glass, x, y, mid, 1.115, .94)
            for dx in (-.186, .186):
                self.panel(trim, x + dx, y - .009, mid, .025, .94)
            self.panel(trim, x, y - .016, mid, 1.123, .032)
        self.box(trim, x, -.072, z, 1.16, .058, .073)
        for s in (-1, 1):
            self.box(trim, x + s * .61, -.063, z, .101, .136, 2.06)
            self.panel("stone_grout", x + s * .65, -.138, z, .021, 2.04)
        self.box("stone_grout", x, -.068, z - 1.096, 1.48, .198, .134)
        self.box("stone_limestone", x, -.097, z - .994, 1.59, .253, .086)
        self.box(trim, x, -.06, z + 1.043, 1.47, .186, .192)
        if shutters:
            self.box("stone_limestone", x, -.091, z + 1.16, 1.564, .23, .061)
            paint = "timber_sage" if variation % 3 else "timber_blue"
            for s in (-1, 1):
                u = x + s * .974
                self.box(paint, u, -.048, z, .475, .079, 1.96)
                self.panel("Tar", u, -.095, z, .369, 1.86)
                for slat in range(16):
                    h = z - .89 + slat * .114
                    self.face(paint, (u - .185, -.14, h), (u + .185, -.14, h),
                              (u + .185, -.099, h + .09), (u - .185, -.099, h + .09))
                for dz in (-.794, .794):
                    self.panel("Iron", u - s * .057, -.149, z + dz, .431, .055)
        else:
            # Shallow splayed brick lintel with a dressed central keystone.
            for i in range(-4, 5):
                center = x + .167 * i
                top = center + .036 * i
                y = -.113 if i else -.164
                self.face("brick_clay" if i else "stone_limestone",
                          (center - .077, y, z + 1.134), (center + .077, y, z + 1.134),
                          (top + .093, y, z + 1.39), (top - .093, y, z + 1.39))

    def door(self, x):
        paint = ("timber_blue", "timber_sage", "timber_heartwood")[self.paint_index(x, 0) % 3]
        self.box("timber_heartwood", x, -.04, 1.49, 2.32, .16, 2.98)
        self.panel(paint, x, -.13, 1.42, 1.97, 2.83)
        self.panel("Tar", x, -.142, 1.29, .029, 2.42)
        for s in (-1, 1):
            for z, height in ((.591, .643), (1.365, .56), (2.094, .635)):
                self.panel("Tar", x + .47 * s, -.144, z, .72, height)
                self.panel(paint, x + .47 * s, -.16, z, .636, height - .092)
            u = x + .171 * s
            self.box("Brass", u, -.175, 1.13, .095, .083, .236)
            self.pole("Brass", (u, -.211, 1.17), (u, -.285, 1.17), .038, .057, 8)
            self.pole("Brass", (u, -.284, 1.17), (u, -.318, 1.17), .056, .029, 8)
        self.box("stone_limestone", x, -.12, 3.02, 2.62, .33, .19)
        # A shallow fanlight below a projecting Georgian pediment.
        self.panel("glass_sash", x, -.152, 2.669, 1.81, .267)
        for i in range(-3, 4):
            self.panel("timber_whitewash", x + i * .225, -.166, 2.669, .029, .271)
        self.box("timber_heartwood", x, -.146, 2.51, 1.94, .086, .063)
        self.face("timber_whitewash", (x - 1.22, -.21, 3.08), (x + 1.22, -.21, 3.08), (x, -.21, 3.59))
        self.face(paint, (x - .88, -.219, 3.13), (x + .88, -.219, 3.13), (x, -.219, 3.49))
        for i in range(-5, 6):
            self.box("stone_limestone", x + i * .205, -.216, 2.891, .09, .137, .103)
        for s in (-1, 1):
            self.pole("stone_limestone", (x + 1.34 * s, -.2, 3.07), (x, -.2, 3.62), .087, sides=4)
            self.box("timber_whitewash", x + 1.064 * s, -.119, 1.46, .14, .221, 2.91)
            for h in (.217, 2.805):
                self.box("stone_grout", x + 1.064 * s, -.132, h, .24, .251, .225)
        self.box("stone_granite", x, -.34, .058, 2.648, .73, .114)
        self.box("stone_grout", x, -.184, .143, 2.29, .466, .077)
        self.lantern(x + 1.36, 2.57)

    def lantern(self, x, z):
        self.box("Iron", x, -.2, z + .25, .085, .48, .08)
        self.box("light_lamp", x, -.37, z, .23, .22, .36)
        self.box("Iron", x, -.37, z - .19, .32, .3, .065)
        self.pole("Iron", (x, -.37, z + .17), (x, -.37, z + .36), .29, .055, 4)
        for s in (-1, 1):
            self.box("Iron", x + s * .116, -.481, z, .033, .034, .36)

    def streetlamp(self, x, y):
        for z, h, r, top in ((0, .13, .242, .225), (.13, .72, .165, .118), (.85, .09, .14, .15),
                             (.94, 1.74, .086, .059), (2.68, .086, .16, .163), (2.77, .14, .138, .21)):
            self.pole("Iron", (x, y, z), (x, y, z + h), r, top, 8)
        self.pole("WarmGlass", (x, y, 2.89), (x, y, 3.53), .183, .303, 6)
        for z, r, h in ((.16, .208, .034), (.788, .157, .045), (1.03, .125, .042),
                         (2.59, .11, .069), (2.913, .222, .069), (3.466, .32, .031), (3.53, .383, .065)):
            self.pole("Iron", (x, y, z), (x, y, z + h), r, sides=10)
        for i in range(6):
            a = i * math.pi / 3
            self.pole("Iron", (x + .187 * math.cos(a), y + .187 * math.sin(a), 2.89),
                      (x + .315 * math.cos(a), y + .315 * math.sin(a), 3.54), .031, sides=4)
            with self.local((x, y, 0), a):
                self.pole("Verdigris", (0, -.166, .214), (0, -.119, .82), .016, sides=4)
                self.face("light_lamp", (-.047, -.175, 2.991), (.047, -.175, 2.991),
                          (.095, -.24, 3.375), (-.095, -.24, 3.375))
                self.face("light_hot", (-.022, -.203, 3.14), (.022, -.203, 3.14), (0, -.248, 3.337))
                self.pole("Iron", (0, -.057, 2.36), (0, -.181, 2.902), .028, sides=4)
        self.pole("Verdigris", (x, y, 3.581), (x, y, 3.82), .399, .129, 6)
        self.pole("Iron", (x, y, 3.82), (x, y, 3.89), .148, .111, 6)
        self.pole("Brass", (x, y, 3.81), (x, y, 4.02), .06, .023, 6)

    def smith_sign(self, x, z):
        """A double-sided painted anvil, suspended on a wrought iron bracket."""
        self.box("Iron", x, -.063, z, .18, .15, .92)
        self.pole("Iron", (x, 0, z), (x, -1.72, z), .048)
        self.pole("Iron", (x, -.08, z + .39), (x, -1.2, z), .034)
        for dy in (-.37, .37):
            self.pole("Brass", (x, -1 + dy, z), (x, -1 + dy, z - .38), .024)
        with self.local((x, -1, z - .793), math.pi * .5):
            self.box("timber_heartwood", 0, 0, 0, 1.219, .114, .842)
            for i in range(2):
                with self.local((0, 0, 0), math.pi * i):
                    self.panel("Brass", 0, -.062, 0, 1.152, .771)
                    self.panel("timber_blue", 0, -.068, 0, 1.11, .725)
                    self.face("Ivory", (-.437, -.079, .184), (-.192, -.079, .049), (.211, -.079, .049),
                              (.276, -.079, .111), (.402, -.079, .108), (.402, -.079, .184))
                    self.panel("Ivory", .036, -.074, -.038, .26, .19)
                    self.face("Ivory", (-.267, -.078, -.185), (.301, -.078, -.185),
                              (.149, -.078, -.091), (-.083, -.078, -.091))

    def ruined_window(self, x, z):
        """Broken pane and diagonal battens fitted over a standard sash."""
        self.panel("Char", x, -.114, z, 1.116, 1.883)
        for s in (-1, 1):
            for dx in (-.397, -.14, .124, .408):
                t = z + s * .95
                b = (x + dx - .133 * s, -.123, t)
                c = (x + dx + .126 * s, -.123, t)
                self.face("glass_sky", c, b, (x + dx + .061, -.147, t - s * self.rng.uniform(.14, .72)))
            self.pole("timber_oak", (x - .73, -.194, z - .52 * s),
                      (x + .76, -.194, z - .74 * s + .284), .119, .11, 4)
        self.pole("timber_pine", (x - .69, -.291, z - .759), (x + .72, -.291, z + .7), .125, .149, 4)
        for s in (-1, 1):
            self.pole("Iron", (x + s * .609, -.377, z + s * .626),
                      (x + s * .609, -.425, z + s * .626), .026)

    def facade(self, width, bays, floors=2, door=True, shutters=True, siding=None):
        height = 3.68 * floors
        if siding:
            self.panel(siding, 0, -.014, height * .5, width, height)
        self.box("stone_ashlar", 0, -.025, .25, width, .13, .5)
        self.box("stone_grout", 0, -.078, .49, width, .164, .082)
        for j in range(bays):
            # Narrow cellar vents between the stone water table and pavement.
            if (door and j == bays // 2) or j % 2:
                continue
            u = width * ((j + .5) / bays - .5)
            self.panel("Tar", u, -.102, .248, .89, .263)
            for k in range(-2, 3):
                self.panel("Pewter", u + .147 * k, -.119, .248, .028, .269)
        for row in range(floors):
            self.box("stone_grout", 0, -.035, 3.61 + 3.68 * row, width, .16, .154)
            for col in range(bays):
                x = width * ((col + .5) / bays - .5)
                if door and col == bays // 2 and row == 0:
                    self.door(x)
                else:
                    self.window(x, 1.96 + 3.65 * row, shutters, self.rng.random() < .115)
        for s in (-1, 1):
            finish = "timber_whitewash" if siding else "brick_clay"
            self.box(finish, s * (width / 2 - .23), -.035, height / 2, .41, .19, height)
        # Lead gutter, collar straps and rainwater head.
        x = width / 2 - .33
        self.pole("Pewter", (x, -.21, .18), (x, -.21, height), .084, sides=8)
        self.pole("Iron", (x, -.21, height - .35), (x, -.21, height), .102, .19, 8)
        self.pole("Iron", (x, -.21, .34), (x, -.43, .12), .089)
        for i in range(floors * 2):
            self.box("Iron", x, -.16, i * 1.76 + .64, .22, .31, .066)
        if floors == 2:
            self.box("timber_heartwood", 0, -.128, 7.42, width, .28, .14)
            self.box("timber_whitewash", 0, -.18, 7.53, width, .35, .092)
            self.pole("Pewter", (-width / 2, -.357, 7.555), (width / 2, -.357, 7.555),
                      .087, sides=8)
            self.pole("Iron", (x, -.206, 7.305), (x, -.356, 7.544), .118, .081, 8)
            for i in range(bays):
                u = width * ((i + .5) / bays - .5)
                self.pole("Iron", (u, -.357, 7.555), (u + .061, -.357, 7.555), .098, sides=8)
            count = int(width / .41)
            for i in range(count):
                self.box("stone_grout", width * ((i + .5) / count - .5), -.16, 7.28, .156, .234, .153)

    def gable(self, width, depth, rise, wall="brick_clay", roof="shingle_slate"):
        """Peaked roof with a front-facing pediment and two sloped slate planes."""
        w = width * .5
        self.face("timber_heartwood", (-w, 0, 0), (-w, depth, 0), (w, depth, 0), (w, 0, 0))
        for y, sign in [(0, 1), (depth, -1)]:
            self.face(wall, (-w * sign, y, 0), (w * sign, y, 0), (0, y, rise))
        # Shared courses carry the slate texture. Only the turned-down edge
        # needs relief at grazing angles. Keep each face in its parent batch.
        rows = max(3, round(math.hypot(w, rise) / .365))
        for s in (-1, 1):
            front, rear = (0, depth) if s > 0 else (depth, 0)
            for i in range(rows):
                a, b = s * w * i / rows, s * w * (i + 1) / rows
                high = rise * (1 - i / rows)
                low = rise * (1 - (i + 1) / rows)
                self.face(roof, (a, front, high), (b, front, low + .022),
                          (b, rear, low + .022), (a, rear, high))
                self.face("Iron", (b, front, low + .022), (b, front, low),
                          (b, rear, low), (b, rear, low + .022))
            self.pole("stone_limestone", (s * w, 0, 0), (0, 0, rise), .142, sides=4)
            self.pole("timber_whitewash", (s * w, -.081, -.137), (0, -.081, rise - .137), .069, sides=4)
            self.box("timber_whitewash", s * (w - .071), depth / 2, -.073, .173, depth, .184)
            self.pole("Pewter", (s * (w + .058), 0, -.013), (s * (w + .058), depth, -.013), .084)
        self.box("Pewter", 0, depth / 2, rise, .24, depth, .13)
        self.box("timber_whitewash", 0, 0, -.04, width, .21, .18)

    def chimney(self, x, y, z):
        # Corbelled crown and recessed soot-black flues, visible from above.
        brick = "brick_clay" if self.paint_index(x, z) % 2 else "brick_rouge"
        self.box(brick, x, y, z + 2.51, 1.34, 1.15, 5.02)
        self.box("brick_mill", x, y, z + 4.69, 1.424, 1.24, .16)
        self.box("brick_clay", x, y, z + 4.853, 1.523, 1.325, .19)
        self.box("stone_ashlar", x, y, z + 4.984, 1.565, 1.381, .105)
        self.box(brick, x, y, z + 5.121, 1.61, 1.42, .201)
        self.box("stone_wet", x, y, z + 5.235, 1.476, 1.309, .069)
        for s in (-1, 1):
            u = x + s * .322
            self.box("brick_clay", u, y, z + 5.32, .541, .778, .148)
            self.box("Tar", u, y, z + 5.384, .426, .661, .044)

    def arched_light(self, x, y, z, r, h):
        """Round-headed window with fan tracery above the spring line."""
        for color, extra, dy in (("Ivory", .129, -.035), ("glass_sash", 0, -.061)):
            radius = r + extra
            outline = [(x - radius, y + dy, z - h), (x + radius, y + dy, z - h)]
            for i in range(13):
                angle = math.pi * i / 12
                outline.append((x + radius * math.cos(angle), y + dy, z + radius * math.sin(angle)))
            self.face(color, *outline)
        self.box("stone_limestone", x, y - .061, z - h, 2*r + .44, .23, .133)
        for i in (-1, 0, 1):
            angle = i * math.pi / 4
            self.pole("timber_whitewash", (x, y - .108, z),
                      (x + r * math.sin(angle), y - .108, z + r * math.cos(angle)), .028, sides=4)
            self.panel("timber_whitewash", x + r * .5 * i, y - .08, z - h/2, .039, h)
        for j in range(5):
            self.panel("timber_whitewash", x, y - .088, z - j * h / 5, 2*r, .051)

    def belfry(self):
        for z, width, h, col in ((0, 6.4, 12, "siding_lime"), (12, 5.4, 4.5, "siding_lime"),
                                 (16.5, 3.6, 3.8, "Ivory"), (20.3, 2.5, 2.2, "stone_limestone")):
            self.box(col, 0, 0, z + h / 2, width, width, h)
            self.box("timber_lime", 0, 0, z + h - .183, width + .39, width + .39, .285)
            self.box("Ivory", 0, 0, z + h, width + .71, width + .71, .191)
            self.box("shingle_lead", 0, 0, z + h + .121, width + .739, width + .739, .082)
        for side in range(4):
            with self.local((0, 0, 0), side * math.pi / 2):
                self.arched_light(0, -3.2, 9.868, .921, 3.48)
                for s in (-1, 1):
                    self.box("Ivory", s * 2.869, -3.213, 6.038, .361, .261, 11.83)
                    self.box("stone_limestone", s * 2.869, -3.263, 11.519, .586, .335, .317)
                self.pole("Brass", (0, -2.68, 14.35), (0, -2.77, 14.35), 1.54, sides=16)
                self.pole("Indigo", (0, -2.76, 14.35), (0, -2.82, 14.35), 1.4, sides=16)
                self.pole("Brass", (0, -2.83, 14.35), (0, -2.952, 14.35), .119, sides=8)
                for x in (-2.385, 2.385):
                    self.box("timber_lime", x, -2.7, 14.35, .253, .284, 4.24)
                    self.box("stone_limestone", x, -2.7, 16.02, .414, .439, .354)
                    self.box("stone_limestone", x, -2.7, 12.41, .44, .401, .415)
                for i in range(12):
                    self.box("timber_lime", (i-5.5) * .428, -2.75, 16.247, .159, .362, .195)
                self.pole("timber_lime", (0, -1.207, 21.35), (0, -1.358, 21.35), .699, sides=12)
                self.pole("Iron", (0, -1.319, 21.35), (0, -1.399, 21.35), .506, sides=12)
                for t in range(12):
                    a = t * math.pi / 6
                    self.panel("Ivory", 1.2 * math.sin(a), -2.84, 14.35 + 1.2 * math.cos(a), .12, .13)
                for x, z in ((-.72, .42), (.29, 1.0)):
                    self.pole("Brass", (0, -2.88, 14.35), (x, -2.88, 14.35 + z), .092, .04, 4)
                for x in (-.67, .67):
                    self.panel("Iron", x, -1.82, 18.3, .94, 2.64)
                    self.pole("Iron", (x, -1.79, 19.62), (x, -1.84, 19.62), .47, sides=8)
                    for j in range(9):
                        self.panel("timber_sage", x, -1.849, 17.49 + j * .259, .871, .094)
                for x in (-1.81, 0, 1.81):
                    self.box("Ivory", x, -1.87, 18.29, .23, .32, 3.72)
                    self.box("stone_limestone", x, -1.93, 19.96, .44, .45, .22)
                self.box("timber_lime", 0, -2.25, 17.32, 4.61, .13, .14)
                for i in range(-6, 7):
                    self.box("timber_lime", i * .367, -2.25, 17, .092, .092, .76)
                # One finial per corner. Adjacent faces meet here.
                self.pole("timber_lime", (2.25, -2.25, 16.5), (2.25, -2.25, 17.92), .157, .11)
                self.pole("Brass", (2.25, -2.25, 17.92), (2.25, -2.25, 18.64), .159, 0)
        self.pole("shingle_lead", (0, 0, 22.52), (0, 0, 23.24), 2.15, 1.632, 8)
        self.pole("shingle_slate", (0, 0, 23.21), (0, 0, 30.2), 1.646, .1, 8)
        for i in range(8):
            with self.local((0, 0, 0), i * math.pi / 4):
                self.pole("Pewter", (1.647, 0, 23.21), (.105, 0, 30.2), .042, .018, 4)
        self.pole("Brass", (0, 0, 29.9), (0, 0, 31.6), .22, 0)
        self.pole("Brass", (-.94, 0, 30.76), (1.03, 0, 30.76), .068)
        for s in (-1, 1):
            self.face("Brass", (-.84, .019*s, 30.76 - .35*s), (-.473, .019*s, 30.76),
                      (-.84, .019*s, 30.76 + .35*s))

    def cluster(self, ring, top, bottom, colors):
        # Shared normals soften the small leaf sprays. Stone chips retain
        # their planar facets and hard edges.
        start = len(self.faces)
        base = len(self.points)
        self.points.extend(self.transform @ v for v in [*ring, top, bottom])
        high = base + len(ring)
        for i in range(len(ring)):
            a, b = base + (i-1) % len(ring), base + i
            self.faces.extend(((a, b, high), (b, a, high+1)))
            for color in colors():
                self.colors.append(self.slots.setdefault(color, len(self.slots)))
        self.smooth_ranges.append((start, len(self.faces)))

    def canopy(self, center, radius, colors, sides=6):
        rng = self.rng
        ring = []
        for i in range(sides):
            a = math.tau * i / sides + rng.uniform(-.23, .23)
            r = radius * rng.uniform(.83, 1.23)
            ring.append(Vector(center) + Vector((r * math.cos(a), r * math.sin(a), rng.uniform(-.3, .3) * r)))
        top = Vector(center) + Vector((.25, .06, .85)) * radius
        bottom = Vector(center) - Vector((.04, .21, .76)) * radius
        if not colors[0].startswith("stone_"):
            self.cluster(ring, top, bottom, lambda: (rng.choice(colors), colors[0]))
            return
        for i in range(sides):
            self.face(rng.choice(colors), ring[i - 1], ring[i], top)
            self.face(colors[0], ring[i], ring[i - 1], bottom)

    def spray(self, center, radius, colors):
        # Broad, shallow leaf pads. The shaded underside is denser near
        # the petiole and the outer lip breaks up into fine points.
        rng = self.rng
        origin = Vector(center)
        a = center[0] * 2.43 + center[1] * .97
        along = Vector((math.cos(a), math.sin(a), .17 * math.sin(center[2])))
        side = Vector((-along.y, along.x, .114 * math.cos(a)))
        rise = Vector((0, 0, .57 + .16 * math.sin(a)))
        rim = []
        for j in range(9):
            theta = j * math.tau / 9 + rng.uniform(-.25, .25)
            r = radius * rng.uniform(.42, .76) if j % 2 else radius * rng.uniform(.97, 1.29)
            v = along * math.cos(theta) + side * (.83 * math.sin(theta))
            rim.append(origin + r * (v + rise * rng.uniform(-.53, .56)))
        top = origin + radius * (rise + side * .12)
        low = origin - radius * (.77 * rise + along * .16)
        self.cluster(rim, top, low, lambda: (rng.choice(colors[1:]), rng.choice(colors[:2])))

    def maple(self, height, detailed=False, palette=None):
        """A tapered leader, staggered scaffold limbs and clusters of terminal shoots."""
        rng = self.rng
        colors = palette or rng.choice([("Sienna", "Copper", "Amber"), ("Sienna", "Amber", "Hazel"),
                                        ("Crimson", "Maple", "Copper"), ("Oak", "Beech", "Hazel"),
                                        ("Moss", "Beech", "Fern")])
        # Detail has its own stream so extra forks do not move later scenery.
        detail = random.Random(str(tuple(self.transform.translation)) + str(height))
        h = height
        up = Vector((0, 0, 1))
        wind = detail.uniform(0, math.tau)
        lean = Vector((math.cos(wind), math.sin(wind), 0))
        cross = Vector((-lean.y, lean.x, 0))
        def leader(t):
            k = max(t, 0)
            return h * (up*t + lean*(.061*k*k) + cross*(.023*math.sin(9*k)*k))
        if detailed:
            rings = []
            for t, radius in ((-.058,.035), (.003,.031), (.087,.022), (.251,.019),
                              (.39,.016), (.52,.012), (.67,.009), (.81,.005), (.965,.001)):
                center = leader(t)
                ring = []
                for j in range(9):
                    a = j*math.tau/9 + .19*t
                    size = radius*h*(1 + .13*math.cos(j*2.67) + .04*math.sin(t*22+j))
                    ring.append(center + Vector((math.cos(a), math.sin(a), 0))*size)
                rings.append(ring)
            self.loft("Bark", rings)
            for j in range(6):
                a = j*math.tau/6 + detail.uniform(-.31,.31)
                toe = Vector((math.cos(a), math.sin(a), 0))*h*detail.uniform(.043,.081)
                self.pole("Bark", leader(.044), toe*.43 + up*h*.008, h*.013, h*.009, 5)
                self.pole("Bark", toe*.43 + up*h*.008, toe - up*.052, h*.009, 0, 4)
        else:
            self.pole("Bark", (0, 0, -.69), leader(.48), .025*h, .013*h, 5)
            self.pole("Bark", leader(.48), leader(.91), .014*h, .002*h, 4)
        count = 11 if detailed else 8
        for i in range(count):
            progress = i / count
            a = i * 2.4 + rng.uniform(-.21, .21) + wind
            d = h * (.254 - .164 * progress) * rng.uniform(.67, 1.2)
            reach = Vector((math.cos(a), math.sin(a), 0))
            side = Vector((-reach.y, reach.x, 0))
            t = .48 + .48*progress + detail.uniform(-.038, .038)
            top = leader(t) + reach*d
            r = h * rng.uniform(.109, .143)
            fork = leader(t - detail.uniform(.205,.271))
            elbow = fork.lerp(top, .55) - up*h*.041 + side*detail.uniform(-.15,.15)*d
            if detailed:
                width = h * (.011 - progress*.007)
                self.pole("Bark", fork, elbow, width, width*.69, 5)
                self.pole("Bark", elbow, top, width*.76, .011, 4)
                self.spray(top, r*.73, colors)
                # A few bare, broken spurs show between the thin lower branches.
                if i < 6:
                    spur = fork.lerp(elbow, .62)
                    end = spur + (reach*.59 - side*.62 - up*.19)*r
                    self.pole("Bark", spur, end, width*.39, .009, 4)
                    self.pole("Bark", end, end + (up*.44 - side*.28)*r, .012, 0, 3)
                for j in range(5):
                    u = a + j * 2.4 + .36
                    lateral = Vector((-math.sin(u), math.cos(u), 0))
                    stem = elbow.lerp(top, detail.uniform(.18, .84))
                    twig = top + Vector((math.cos(u), math.sin(u), rng.uniform(-.78, .81))) * r * rng.uniform(.62, 1.02)
                    elbow2 = stem.lerp(twig,.61) + r*(lateral*detail.uniform(-.2,.18) - up*.092)
                    self.pole("Bark", stem, elbow2, h*.0039, .017, 4)
                    self.pole("Bark", elbow2, twig, .019, .007, 3)
                    self.spray(twig, .51*r, colors)
                    for sign in (-1, 1):
                        direction = Vector((math.cos(u), math.sin(u), rng.uniform(-.21, 1.22))) + lateral * sign * .84
                        tip = twig + direction * r * .41
                        base = elbow2.lerp(twig, detail.uniform(.52,.94))
                        self.pole("Bark", base, tip, h*.0019, .004, 3)
                        self.canopy(tip, .213*r, colors, 5)
                        # Fan four folded leaves out from this shoot, with the
                        # warm upper faces catching the existing canopy wind.
                        for k in range(4):
                            jitter = Vector(tuple(rng.uniform(-.29, .29) for _ in range(3)))
                            c = base.lerp(tip,.64 + k*.12) + jitter*r*.29
                            ray = direction*.103 + jitter*.42 + lateral*(.16 if k % 2 else -.16)
                            vein = r * ray
                            width = Vector((-ray.y,ray.x,0)).normalized() * r*rng.uniform(.032,.079)
                            fold = c + vein*.47 - up*r*.024
                            tint = rng.choice(colors)
                            self.face(tint, c, fold-width, c+vein, fold+width)
            else:
                if i < 4:
                    self.pole("Bark", fork, top, h*.012, 0, 4)
                self.spray(top, r*1.34, colors)

    def pine(self, h, distant=False):
        # Wind-sculpted lateral sprays, with a drooping central rib that
        # curls back toward the sky near the tips of the higher boughs.
        detail = random.Random(str(tuple(self.transform.translation)) + str(h))
        phase = detail.uniform(0, math.tau)
        self.pole("Bark", (0, 0, -.74), (0, 0, h), .017*h, .001*h, 5)
        if self.dense_pines and distant:
            for i in range(4):
                center = Vector((.007*i, -.004*i, .32 + .164*i)) * h
                ring = []
                for j in range(7):
                    a = j*math.tau/7 + i*1.42 + phase
                    r = h * (.191-.037*i) * (1 + .186 * math.sin(5*a))
                    ring.append(center + Vector((math.cos(a)*r, math.sin(a)*r, .024*h*math.sin(a*3))))
                self.cluster(ring, center + Vector((0,0,.217*h)), center - Vector((0,0,.088*h)),
                             lambda: ("Spruce", "Pine"))
        count = 15 if distant else 57
        up = Vector((0,0,1))
        for i in range(count):
            t = i / count
            angle = i*2.4 + phase + detail.uniform(-.16,.16)
            length = h * (.26 - t*.208) * self.rng.uniform(.7, 1.16)
            axis = Vector((math.cos(angle), math.sin(angle), 0))
            side = Vector((-axis.y,axis.x,0))
            start = up*h*(.302 + t*.663 + detail.uniform(-.012,.012))
            tip = start + axis*length + up*h*((t-.75)*.12 + detail.uniform(-.022,.022))
            mid = start.lerp(tip,.64) - up*length*.119
            spread = side * length * (.68 if distant else .38)
            tint = "Spruce" if i % 4 else "Pine"
            if distant:
                self.face(tint, start, mid-spread, tip, mid+spread)
                self.face("Pine", tip, mid-spread, start-up*.054*h, mid+spread)
                continue
            if i < 34:
                self.pole("Bark", start, mid, .004*h, .009, 3)
            for sign in (-1,1):
                outer = mid + spread*sign - up*length*detail.uniform(.04,.17)
                edge = tip.lerp(outer,.47) + axis*length*.09
                self.face(tint, start, outer, mid)
                self.face("Pine", start-up*h*.019, mid-up*h*.026, outer)
                self.face(tint, mid, outer, edge, tip)
                # The pendant sprays at each side leave gaps between whorls.
                for frac in (.27,.58,.82):
                    p = start.lerp(mid, frac)
                    vane = p + (outer-mid)*detail.uniform(.71,1.18) + axis*length*.21
                    self.face("Pine" if frac < .5 else tint, p, vane, p+axis*length*.22)

    def woodland(self, distance, h, count):
        # Close-packed outside the play space, with simpler silhouettes than foreground trees.
        for i in range(count):
            a = math.tau * i / count + self.rng.uniform(-.01, .01)
            d = distance * self.rng.uniform(.96, 1.10)
            x, y = math.cos(a) * d, math.sin(a) * d
            height = h * self.rng.uniform(.69, 1.35)
            with self.local((x, y, 0)):
                if i % 4 == 0:
                    self.pine(height * 1.23, distant=True)
                else:
                    rise = Vector((0,0,height))
                    lean = Vector((math.cos(i*3.9), math.sin(i*3.9), 0))*height*.061
                    trunk = rise*.67 + lean
                    self.pole("Bark", (0, 0, -2), trunk, height*.023, height*.009, 4)
                    colors = self.rng.choice([("Sienna", "Copper", "Amber"), ("Oak", "Beech", "Fern"),
                                              ("Crimson", "Maple", "Copper"), ("Pine", "Spruce", "Oak")])
                    for j in range(3):
                        direction = j*2.32 + i*2.17
                        reach = Vector((math.cos(direction), math.sin(direction), 0))
                        tip = lean + reach*height*(.216-.055*j) + rise*(.452+.168*j)
                        self.pole("Bark", trunk*(.43+.19*j), tip, .012*height, 0, 3)
                        self.spray(tip, height*(.388-.037*j), colors)

    def ridges(self, distance, height):
        # Four overlapping lines of receding hills. Fronts face the play space.
        for i, color in enumerate(("Hollow", "Ridge", "Summit", "Ridge")):
            ring = []
            for j in range(96):
                a = j * math.tau / 96
                d = distance * (1.0 + .28 * i + self.rng.uniform(-.03, .03))
                h = height * (.47 + i * .38 + .31 * math.sin(4 * a + i * 2.6)
                              + .112 * math.cos(9 * a + 1.4 * i) + self.rng.uniform(-.04, .04))
                ring.append((d * math.cos(a), d * math.sin(a), h))
            for j, (x, y, z) in enumerate(ring):
                a, b, c = ring[j - 1]
                self.face(color, (.81 * x, .81 * y, -7), (.81 * a, .81 * b, -7), (a, b, c), (x, y, z))

    def leaves(self, x, y, z, count, radius):
        for _ in range(count):
            a = self.rng.random() * math.tau
            d = radius * self.rng.random()
            p = Vector((x + d * math.cos(a), y + d * math.sin(a), z + self.rng.uniform(.006, .018)))
            size = self.rng.uniform(.034, .086)
            side = Vector((math.cos(a), math.sin(a), 0)) * size
            fwd = Vector((-math.sin(a), math.cos(a), .15)) * size
            color = self.rng.choice(["Hazel", "Sienna", "Copper", "Amber", "Straw"])
            # Curl each fallen blade along its midrib so low light catches it.
            vein = p + Vector((0, 0, size*.15))
            self.face(color, p-side, p-fwd*.62-side*.16, p+side, vein)
            self.face(color, p-side, vein, p+side, p+fwd*.56-side*.28)

    def grasses(self, x, y, z, count):
        # Gather blades around small shared crowns. Bow the tips into the
        # prevailing wind, alternating dark green bases and dry seed stalks.
        for i in range(count):
            a = self.rng.random() * math.tau
            offset = Vector((self.rng.uniform(-.5,.5), self.rng.uniform(-.4,.4), 0))
            if i % 4 == 0:
                root = Vector((x,y,z-.037)) + offset*.86
            foot = root + offset*.19
            width = Vector((math.cos(a),math.sin(a),0))*self.rng.uniform(.008,.022)
            drift = Vector((self.rng.uniform(-.13,.22),.059,0))
            drift += Vector((-math.sin(a),math.cos(a),0))*.092
            rise = Vector((0,0,self.rng.uniform(.2,.6)))
            tip = foot + drift + rise
            mid = foot + drift*.29 + rise*.66
            tint = self.rng.choice(["blades_Straw", "blades_Moss", "blades_Fern"])
            self.face("blades_Moss", foot-width, foot+width, mid+width*.58, mid-width*.58)
            self.face(tint, mid-width*.58, mid+width*.58, tip)
            if i % 7 == 0:
                self.face("blades_Straw", tip, tip-width*.69-rise*.09, tip+drift*.36+rise*.19)

    def fieldstone(self, x, y, z, r):
        """Low river-worn shale, half buried in the soil."""
        rng = self.rng
        width = rng.uniform(.57, .93)
        lean = rng.uniform(-.11, .12)
        h = rng.uniform(.32, .57)
        outline = []
        for i in range(7):
            a = (i + rng.uniform(-.18,.18)) * math.tau/7
            size = rng.uniform(.81, 1.12)
            outline.append((size * math.cos(a), width * size * math.sin(a)))
        rings = []
        for scale, t in ((1, -.49), (.91, .52), (.52, .94)):
            rings.append([(scale * u + .09*t, scale * v, h*t + lean*u + rng.uniform(-.046,.046))
                          for u, v in outline])
        with self.local((x, y, z), rng.uniform(0, math.tau)):
            self.loft(rng.choice(("stone_wet","stone_granite","stone_ashlar")),
                      [[(a*r, b*r, c*r) for a,b,c in ring] for ring in rings])

    def tuft(self, x, y, z, height):
        """A handful of narrow blades curving away from a shared root."""
        rng = self.rng
        for i in range(10):
            a = i*2.4 + rng.uniform(-.29, .29)
            axis = Vector((math.cos(a),math.sin(a),0))
            side = Vector((-axis.y,axis.x,0)) * rng.uniform(.006, .014)
            foot = Vector((x,y,z-.033)) + axis * rng.uniform(.008, .093)
            h = height * rng.uniform(.59, 1.22)
            bend = axis * h * rng.uniform(.32, 1.014)
            waist = foot + .32*bend + Vector((.011,0,h*.69))
            tip = foot + bend + Vector((.069,0,h))
            if i % 2:
                side = -side
            mat = rng.choice(("blades_Moss","blades_Fern","blades_Beech","blades_Straw"))
            self.face(mat, foot-side, foot+side, waist+side*.57, waist-side*.57)
            self.face(mat, waist-side*.57, waist+side*.57, tip)
            if i == 3 or i == 8:
                awn = tip - waist
                for k in range(3):
                    root = tip + awn*(k*.19)
                    ear = side*(1.43 if k%2 else -1.43)
                    self.face("blades_Straw", root-ear*.33, root+ear*.33, root+awn*.4+ear)

    def briar(self, x, y, z, height):
        """Late-season brush with arched canes and pairs of individual leaves."""
        rng = self.rng
        tips = rng.choice((("Fern", "Beech", "Hazel"), ("Oak", "Moss", "Fern"),
                           ("Sienna", "Amber", "Hazel")))
        base = Vector((x,y,z-.065))
        for j in range(6):
            a = j*2.4 + rng.uniform(-.45,.45)
            along = Vector((math.cos(a),math.sin(a),0))
            side = Vector((-along.y,along.x,0))
            h = height * rng.uniform(.73,1.34)
            tip = base + along*h*rng.uniform(.57,1.15) + Vector((0,0,h))
            joint = base.lerp(tip,.40) + Vector((0,0,.31*h))
            self.pole("Bark", base, joint, .013, .008, 3)
            self.pole("Bark", joint, tip, .008, 0, 3)
            for k in range(4):
                p = joint.lerp(tip,.04+.29*k)
                for sign in (-1,1):
                    v = (side*sign + .51*along + Vector((0,0,rng.uniform(-.3,.65)))) * rng.uniform(.099,.179)
                    w = (along*.043 + Vector((0,0,rng.uniform(-.035,.035)))) * sign
                    mid = p + v*.51 + Vector((0,0,.015))
                    tip_color = rng.choice(tips)
                    self.face("blades_" + (tip_color if k else tips[0]), p, mid+w, p+v, mid-w)

    def banner(self, x, y, z):
        # Continental Militia pennant with a gold star, pinned by a wrought crossbar.
        self.pole("Iron", (x - .76, y, z), (x + .76, y, z), .064)
        def fold(u, v):
            depth = .078 * math.sin(u * 18 + v) + .039 * math.sin(u * 29 - v * .73)
            return x + u, y - .087 + depth, z - v
        for i in range(16):
            l, r = (i-8) * .0775, (i-7) * .0775
            hem = "Ivory" if i in (1, 14) else "Indigo"
            for v, w, cloth in [(0, 1.5, hem), (1.5, 2.82, hem), (2.82, 3, "Carmine")]:
                self.face(cloth, fold(l, w), fold(r, w), fold(r, v), fold(l, v))
            self.face(hem, fold(l, 3.81 - abs(l)), fold(r, 3.81 - abs(r)), fold(r, 3), fold(l, 3))
        vertices = []
        for i in range(10):
            a = i * math.tau / 10
            radius = .4 if i % 2 == 0 else .17
            vertices.append((x - math.sin(a) * radius, y - .217, z - 1.52 + math.cos(a) * radius))
        self.face("Brass", *vertices)

    def cask(self, x, y, z):
        for i in range(18):
            a = math.tau * i / 18
            b = math.tau * (i + 1) / 18
            color = self.rng.choice(["timber_oak", "timber_pine", "timber_oak"])
            for lo, hi, r0, r1 in ((0, .51, .34, .401), (.51, 1.02, .401, .34)):
                self.face(color, (x + r0 * math.cos(a), y + r0 * math.sin(a), z + lo),
                          (x + r0 * math.cos(b), y + r0 * math.sin(b), z + lo),
                          (x + r1 * math.cos(b), y + r1 * math.sin(b), z + hi),
                          (x + r1 * math.cos(a), y + r1 * math.sin(a), z + hi))
        self.pole("timber_oak", (x, y, z + .97), (x, y, z + 1.016), .34, sides=18)
        for dz, radius in ((.074, .36), (.31, .389), (.72, .389), (.968, .36)):
            self.pole("Iron", (x, y, z + dz - .028), (x, y, z + dz + .028), radius, sides=18)


def courtyard_gate(art):
    """Painted meetinghouse front on the existing closed gate and stone piers."""
    # Preserve the full gate behind the recessed street entrance. The nave
    # carries the roof back to the square tower beyond the courtyard wall.
    art.box("timber_lime", 0, 19.86, 3.92, 6.1, .42, 7.84)
    art.box("siding_lime", 0, 25.41, 4.34, 8.971, 10.49, 8.68)
    art.box("siding_lime", 0, 19.602, 5.79, 6.064, .19, 4.126)
    art.box("timber_lime", 0, 19.385, 3.746, 6.088, .337, .174)
    art.box("stone_limestone", 0, 19.375, 7.699, 6.122, .46, .25)
    art.arched_light(0, 19.5, 6.392, .795, 2.24)

    # The wicket is set back 30 cm from the casing, with a glazed transom.
    art.box("timber_heartwood", 0, 19.62, 1.67, 2.462, .14, 3.34)
    art.panel("glass_sky", 0, 19.529, 3.024, 2.23, .412)
    for j in range(-3, 4):
        art.panel("Ivory", j * .301, 19.493, 3.024, .031, .414)
    art.box("timber_lime", 0, 19.47, 2.792, 2.265, .211, .105)
    art.box("Ivory", 0, 19.318, 3.347, 2.976, .576, .189)
    art.box("stone_limestone", 0, 19.286, 3.502, 3.136, .729, .163)
    art.box("stone_ashlar", 0, 19.209, .105, 3.216, .924, .196)
    art.box("stone_limestone", 0, 19.33, .239, 2.914, .653, .128)
    for s in (-1, 1):
        art.box("siding_lime", s * 2.143, 19.601, 1.849, 1.802, .193, 3.734)
        art.box("stone_ashlar", s * 2.194, 19.449, .289, 1.723, .432, .578)
        art.box("stone_limestone", s * 2.21, 19.386, .611, 1.711, .559, .136)
        art.arched_light(2.198 * s, 19.489, 2.697, .448, 1.544)
        art.arched_light(2.198 * s, 19.5, 6.032, .494, 1.871)
        for z in (.987, 3.295, 4.083, 6.914):
            art.box("Iron", s * 2.867, 19.385, z, .306, .212, .094)
            art.pole("Pewter", (s * 2.953, 19.299, z - .167),
                     (s * 2.953, 19.299, z + .167), .053)

        art.box("timber_sage", s * .566, 19.523, 1.505, 1.103, .087, 2.479)
        for z, h in ((.691, .508), (1.402, .561), (2.234, .774)):
            art.panel("timber_blue", s * .566, 19.466, z, .814, h)
            art.panel("timber_sage", s * .566, 19.447, z, .734, h - .089)
        art.box("Brass", s * .114, 19.436, 1.361, .111, .105, .298)
        art.pole("Brass", (s * .114, 19.401, 1.413), (s * .114, 19.296, 1.413), .041, .076, 8)
        art.box("Ivory", s * 1.26, 19.411, 1.767, .278, .489, 3.058)
        for h in (.416, 3.186):
            art.box("timber_lime", s * 1.26, 19.346, h, .406, .607, .202)

        # Panelled pilasters wrap the original structural posts. Their
        # returns cover the recess on both sides of the gate.
        x = 3.8 * s
        art.box("stone_grout", x, 19.6, .433, 1.748, 1.75, .866)
        art.box("stone_limestone", x, 19.59, .912, 1.813, 1.87, .156)
        art.box("timber_lime", x, 19.481, 4.183, 1.541, 1.554, 6.439)
        art.box("Ivory", x, 18.703, 4.175, 1.199, .192, 6.249)
        for dx in (-.411, 0, .411):
            art.panel("timber_lime", x + dx, 18.589, 4.178, .251, 5.959)
        for z, w, d, h in ((1.084, 1.578, 1.891, .222), (7.303, 1.574, 1.927, .194),
                            (7.497, 1.719, 2.044, .232), (7.741, 1.861, 2.137, .291)):
            art.box("stone_limestone", x, 19.523, z, w, d, h)
        with art.local((0, 18.593, 0)):
            art.lantern(x, 2.86)

    # Projecting cornice, dentils and radiating sash under the pediment.
    art.box("Ivory", 0, 19.394, 8.151, 9.411, 1.961, .571)
    art.box("timber_lime", 0, 19.331, 8.571, 9.995, 2.084, .189)
    for i in range(-11, 12):
        art.box("stone_limestone", i * .408, 18.418, 8.414, .191, .174, .185)
    with art.local((0, 18.7, 8.66)):
        art.gable(10.15, 11.626, 2.84, wall="siding_lime")
        for s in (-1, 1):
            art.pole("Ivory", (s * 4.87, -.163, -.012), (0, -.163, 2.691), .098, sides=4)
        for r, depth, color in ((.884, .104, "Ivory"), (.772, .129, "stone_grout"),
                                (.697, .162, "glass_sash"), (.174, .251, "timber_lime")):
            art.pole(color, (0, .017, 1.226), (0, -depth, 1.226), r, sides=24)
        for i in range(12):
            a = i * math.pi / 6
            art.pole("timber_lime", (0, -.196, 1.226),
                     (.689 * math.cos(a), -.196, 1.226 + .689 * math.sin(a)), .027, sides=4)


def courtyard_streets(art):
    # Keep the Pilot's approaches, Frame pads, and grapple lanes open.
    with art.local((8.31, -.91, 0), .214):
        art.handcart()
    with art.local((6.52, 1.68, 0), .031):
        art.sandbags(3, 4)
        art.rubble_trail(2.7, 42)
    with art.local((-7.17, 3.16, 0), math.pi):
        art.sandbags(4, 3)
    with art.local((-7.48, 1.49, 0), -.194):
        art.sandbags(2, 2)
    with art.local((11.72, 19.51, 0), -.052):
        art.sandbags(4, 3)
    with art.local((-5.8, -19.51, 0), math.pi):
        art.sandbags(3, 2)
    with art.local((-17.79, -18.61, 0), 1.45):
        art.handcart()
    for s in (-1, 1):
        with art.local((7.8*s, 2.049, 0)):
            for _ in range(9):
                art.shot_damage(art.rng.uniform(-2.21, 2.23), art.rng.uniform(.34, .88), art.rng.uniform(.023, .071))
            art.rubble_trail(4.75, 49)
        with art.local((s * 10.58, 2.46, 0)):
            art.leaves(0, 0, 0, 52, 1.4)
        # A few ejected casings beneath the protected side of each firing position.
        for j in range(19):
            with art.local((s * art.rng.uniform(6, 9), art.rng.uniform(3.23, 4.68), .014), j * 2.4):
                art.pole("Brass", (0, 0, 0), (.078, 0, 0), .014, .012, 5)
    art.flush("FoundryBarricades")

    for i in range(4):
        with art.local((0, 0, 0), math.pi * i / 2):
            # Narrow brick aprons meet the road along broken stone kerbs.
            for s in (-1, 1):
                left = 4.74 if i == 0 else .035
                width = 18.61 - left
                art.box("brick_clay", (left + width / 2) * s, 19.38, .011, width, 1.24, .024)
                count = round(width / 1.11)
                for j in range(count):
                    mat = art.rng.choice(("stone_granite", "stone_ashlar", "stone_wet"))
                    art.box(mat, s * (left + (j + .5) * width / count), 18.687, .028,
                            width / count - .024, .226, art.rng.uniform(.06, .09))
                art.leaves(s * 13.6, 18.1, .019, 32, 2.16)
                with art.local((s * 6.68, 18.581, 0)):
                    art.rubble_trail(4.07, 38)
                width = 15.35 if i == 0 else 19.915
                with art.local((s * (20 - width / 2), 20, 0)):
                    if (i + s) % 3 != 0:
                        art.ivy(s * width * .443, 7.29, art.rng.uniform(2, 4.9))
                    if (i == 0 and s < 0) or (i in (1, 2) and s > 0):
                        bay = (1 if s < 0 else -1) * width / (5 if i == 0 else 7)
                        art.ruined_window(bay, 1.96)
                        with art.local((bay, -.12, .024)):
                            art.rubble_trail(1.92, 39)
                    x = (width / (5 if i == 0 else 7)) * 1.5 * s
                    with art.local((x, -.029, 0)):
                        for _ in range(7):
                            art.shot_damage(art.rng.uniform(-.27, .24), art.rng.uniform(1.19, 3.06),
                                            art.rng.uniform(.024, .098))
                if i == 2 or (i == 3 and s == 1):
                    art.cask(8.18 * s, 19.23, .02)
                    art.cask(7.28 * s, 19.37, .02)
    with art.local((-14.1, 8, 0), math.pi / 2):
        art.smith_sign(-3.93, 5.16)
        art.ruined_window(0, 1.96)
        art.ivy(-6.196, 5.2, 4.21)
        art.rubble_trail(13.3, 82)
    with art.local((20, -7.8, 0), -math.pi / 2):
        art.smith_sign(0, 3.8)
    for s in (-1, 1):
        art.streetlamp(12.16 * s, -5.39)
        art.cask(s * 6.16, 19.14, .026)
        art.cask(s * 7.01, 19.386, .026)
    art.flush("WeatheredShopfronts")


def cradle_and_masonry(art):
    # Hydraulic rams and docking jaws wrap the existing steel supports.
    # The hatch face and the open space between legs stay clear.
    with art.local((10.5, 14.21, 0)):
        for s in (-1, 1):
            x = .85 * s
            for h in (.293, 1.761, 3.766):
                art.box("Pewter", x, 0, h, .914, 1.162, .229)
                art.box("Iron", x, 0, h-.092, .965, 1.197, .079)
            art.pole("Pewter", (x, -.55, .44), (x, -.55, 1.69), .205, .188, 8)
            art.pole("Iron", (x, -.55, 1.69), (x, -.55, 3.67), .148, sides=8)
            art.pole("Brass", (x+.27*s, -.57, .359), (x+.27*s, -.57, 3.71), .047)
            for dx in (-.257, .257):
                for z in (.294, 1.79, 3.779):
                    art.pole("Iron", (x+dx, -.558, z), (x+dx, -.629, z), .055, sides=6)
            art.box("Pewter", x, 0, .067, 1.028, 1.321, .134)
            art.box("Pewter", x, .74, 6.798, .718, 1.409, .379)
            art.box("Iron", x, .44, 6.962, .429, 1.151, .282)
            for z in (5.131, 5.607, 6.088):
                art.box("Iron", x, -.176, z, .244, .207, .124)
            art.pole("Pewter", (x, -.071, 4.264), (x, -.071, 4.986), .273, .19, 8)
            art.pole("Iron", (x, -.409, 4.347), (x, -.091, 4.997), .093, sides=4)
        for z in (4.927, 5.153, 5.379):
            art.box("Pewter", 0, -.131, z, 1.283, .074, .088)
        art.panel("glass_sash", 0, -.147, 5.916, 1.169, .632)
        art.box("Iron", 0, -.129, 6.667, 1.44, .184, .163)
        art.box("Pewter", 0, -1.302, 4.166, 2.438, .086, .12)
        for i in range(-5, 6):
            x = i * .204
            art.face("Brass", (x-.106, -1.297, 3.968), (x-.03, -1.297, 3.968),
                     (x+.077, -1.297, 4.112), (x, -1.297, 4.112))
    for s in (-1, 1):
        x = s*7.8
        for i in range(8):
            art.box("stone_grout" if i%3 else "stone_limestone",
                    x + (i-3.5)*.623, 2.5, 1.271, .597, 1.051, art.rng.uniform(.152,.179))
        for row in range(4):
            k = -2.39
            while k < 2.364:
                w = min(2.395-k, art.rng.uniform(.524, 1.073))
                mat = art.rng.choice(("stone_wet", "stone_ashlar", "stone_granite"))
                art.box(mat, x+k+w*.5, 2.5, row*.301+.132, w-.022, art.rng.uniform(.89, .937), .269)
                k += w
    art.flush("BoardingRigAndCover")


def courtyard_props(art):
    # Well capstones, winch, rope, and bucket. Leave the hatch and grapple lines open.
    for i in range(8):
        with art.local((0, 0, 0), math.tau * i / 8):
            art.box("stone_limestone" if i % 3 else "stone_grout", 0, -1.342, 1.112, 1.10, .47, .081)
            for j in range(4):
                x = (.42 if j % 2 else -.42)
                art.box("stone_ashlar", x, -1.526, j * .258 + .129, .389, .056, .233)
                art.box("stone_grout" if j == 0 else "stone_ashlar", -x * .49, -1.526, j * .258 + .129, .81, .07, .233)
            art.box("stone_wet", 0, -1.66, .014, 1.36, .28, .049)
            art.leaves(0, -1.87, 0, 13, .43)
    art.pole("timber_oak", (-1.75, 0, 2.34), (1.7, 0, 2.34), .12, sides=9)
    art.pole("Iron", (-1.74, 0, 2.34), (-1.74, 0, 1.94), .049)
    art.pole("timber_pine", (-1.74, 0, 1.94), (-1.96, 0, 1.94), .075)
    for i in range(9):
        art.pole("Straw", (i * .056 - .25, 0, 2.34), (i * .056 - .2, 0, 2.34), .17, sides=9)
    art.pole("Straw", (0, -.15, .97), (0, -.15, 2.34), .028)
    art.pole("timber_pine", (0, -.15, .72), (0, -.15, 1.098), .157, .226, 9)
    art.pole("Iron", (0, -.15, 1.078), (0, -.15, 1.116), .24, sides=9)
    for x, y, z, size in [(-9.8, .8, .5, 1), (-8.6, .4, .38, .76), (9.6, .9, .55, 1.1), (9.6, .9, 1.48, .76)]:
        for i in range(4):
            with art.local((x, y, z), i * math.pi / 2):
                for s in (-1, 1):
                    art.box("timber_oak", 0, -.5 * size, s * .431 * size, size, .083, .128)
                    art.box("Iron", s * .412 * size, -.512 * size, 0, .057, .062, size)
                    for t in (-1, 1):
                        art.pole("Pewter", (s * .409 * size, -.54 * size, t * .421 * size),
                                 (s * .409 * size, -.57 * size, t * .421 * size), .03)
                art.pole("timber_oak", (-.43 * size, -.5 * size, -.42 * size),
                         (.43 * size, -.5 * size, .42 * size), .082, sides=4)
    for x, y, z in [(-6.23, 1.45, 0), (8.46, 1.41, 0), (-18.8, -5.8, 0), (-18.4, -6.61, 0),
                    (18.1, 3.2, 3.5), (18.4, 4.1, 3.5), (14, 10.8, 3.5)]:
        art.cask(x, y, z)
    for y in (3.8, 10.2):
        art.box("timber_heartwood", 13.12, y, 4.55, .32, 3.65, .139)
        for i in range(-5, 6):
            art.box("timber_pine", 13.12, y + .33 * i, 4.04, .273, .082, .97)
    # Cross braces, handrails and strapping follow the slope of the ramp.
    for x in (13.19, 16.01):
        art.pole("timber_heartwood", (x, -4.96, .015), (x, 2.02, 3.5), .117, sides=4)
        for i in range(6):
            y = -4.49 + i * 1.23
            h = (y + 5) * .5
            art.box("timber_oak", x, y, h * .5, .15, .21, h)
            art.box("Iron", x, y, h - .19, .18, .235, .082)
            if i > 0:
                art.pole("timber_heartwood", (x, y - 1.13, .06), (x, y, h - .17), .084, sides=4)
    for i in range(23):
        y = -4.82 + .3 * i
        art.box("timber_heartwood", 14.6, y, (y + 5) * .5, 2.77, .086, .046)
    for i in range(10):
        art.box("timber_heartwood", 13.034, 2.57 + i, 3.24, .33, .16, .42)
    for x in (13.3, 19.3):
        for y in (2.3, 7, 11.7):
            for sign in (-1, 1):
                if 2 < y + sign < 12:
                    art.pole("timber_heartwood", (x, y, 2.13), (x, y + sign, 3.2), .15, sides=4)
    for s in (-1, 1):
        for i in range(5):
            art.box("Brass", 10.5 + s * .85, 13.627, 2.5 + .25 * i, .72, .09, .065)
        art.box("Pewter", 10.5 + s * .9, 14.19, 5.67, .23, .29, 2.24)
    art.box("Tar", 10.5, 14.17, 5.72, 1.51, .15, 1.94)
    art.box("light_lamp", 10.5, 14.065, 6.46, 1.35, .096, .091)
    for s in (-1, 1):
        art.streetlamp(10.59 * s, 2.5)
        for y in (-8.51, 8.51):
            art.box("stone_wet", 1.743 * s, y, .017, .131, 10.98, .056)
            for i in range(5):
                art.box("Iron", 1.89 * s, y - 3.81 + 1.92 * i, .006, .286, .71, .022)
                for k in range(-3, 4):
                    art.box("Pewter", 1.89 * s, y - 3.81 + 1.92 * i + k * .096, .022, .29, .038, .014)


def dress_courtyard():
    art = Scenery(1776)
    for i in range(4):
        with art.local((0, 0, 0), i * math.pi / 2):
            for side in (-1, 1):
                width = 15.35 if i == 0 else 19.915
                with art.local(((20 - width / 2) * side, 20, 0)):
                    boarding = {(0, 1): "siding_cream", (1, -1): "siding_clay",
                                (2, 1): "siding_moss", (3, 1): "siding_moss"}.get((i, side))
                    art.facade(width, 5 if i == 0 else 7, door=i != 0, shutters=i != 3, siding=boarding)
                    # Set roofs behind the walkable eaves.
                    art.box("brick_clay", 0, 5.6, 3.92, width, 9.3, 7.84)
                    if (i + side) % 3 == 1:
                        with art.local((0, 1.04, 7.83)):
                            art.gable(width, 9.2, 4.38, wall=boarding or "brick_mill")
                            art.window(0, 1.5)
                    else:
                        with art.local((width * .5, 5.62, 7.83), math.pi / 2):
                            art.gable(9.46, width, 3.73)
                        for dx in (-.28, 0, .28):
                            with art.local((dx * width, 1.72, 8.28)):
                                art.box("timber_sage", 0, 1.46, 1.33, 2.16, 2.92, 2.66)
                                art.window(0, 1.38)
                                with art.local((0, -.12, 2.66)):
                                    art.gable(2.45, 3.3, .87, wall="timber_whitewash")
                    art.chimney(.39 * width * side, 4, 8.29)
    with art.local((-14.1, 8, 0), math.pi / 2):
        art.facade(14, 5, floors=1, door=False, shutters=False)
        art.banner(4.27, -.34, 5.49)
        for x in (-5.55, -2.8, 0, 2.8, 5.55):
            art.box("timber_heartwood", x, -.053, 4.47, 1.29, .142, 1.02)
            for j in range(-3, 4):
                art.box("Pewter", x, -.143, 4.47 + j * .126, 1.16, .101, .036)
        art.box("Iron", 0, -.13, 5.23, 14, .26, .13)
        art.lantern(-5.65, 3.72)
    courtyard_gate(art)
    with art.local((0, 30.8, 1.37)):
        art.belfry()
    art.flush("FoundryRow")
    courtyard_props(art)
    art.flush("WellAndWorkshop")
    for x, y, h, colors in [(-16.5, 16.5, 11.5, ("Sienna", "Amber", "Honey")),
                            (16.5, 16.8, 12.9, ("Oak", "Beech", "Hazel")),
                            (-17, -14, 11.6, ("Maple", "Sienna", "Amber"))]:
        with art.local((x, y, 0)):
            art.maple(h, detailed=True, palette=colors)
    art.woodland(47, 11, 34)
    art.ridges(66, 15)
    art.flush("FoundryMaples", foliage=True)
    for x, y in ((-16.5, 16.5), (16.5, 16.8), (-17, -14)):
        art.leaves(x, y, 0, 118, 6)
    for s in (-1, 1):
        for _ in range(16):
            x, y = s * art.rng.uniform(3, 17.6), art.rng.uniform(-17, 17)
            art.leaves(x, y, 0, 19, 2.7)
        for y in (-8, 9):
            art.leaves(s * .8, y, .04, 28, .86)
        for x in (-9, -6.2, 6.2, 9):
            art.grasses(x, 2.5 + s * .56, 0, 22)
        for x in (-15, -4, 7, 14):
            art.grasses(x, s * 19.54, 0, 22)
            art.grasses(s * 19.6, x, 0, 18)
    art.leaves(15.89, 9.77, 3.5, 56, 1.79)
    art.flush("CourtyardGroundCover")
    courtyard_streets(Scenery(1779))
    cradle_and_masonry(art)
    art.uplands(63, 19, 9)
    art.flush("RiverGorge")

