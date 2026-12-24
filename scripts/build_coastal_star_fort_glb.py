import math
import os
import sys
import bpy

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from sector_art import Scenery, material


def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def make_mat(name, rgba):
    mat = bpy.data.materials.new(name=name)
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


def tower(art):
    for i in range(4):
        with art.local((0, 0, 0), i * math.pi / 2):
            art.box("timber_heartwood", -1.65, -1.65, 5.4, .45, .45, 10.79)
            art.box("stone_granite", 0, -1.74, .71, 3.84, .37, 1.42)
            for z in (1.48, 5.11):
                art.box("Iron", 0, -1.79, z, 3.77, .31, .32)
                for s in (-1, 1):
                    art.pole("timber_oak", (s * -1.63, -1.84, z), (s * 1.63, -1.84, z + 3.43), .21, sides=4)
            art.panel("Tar", 0, -1.74, 9.63, 2.87, 1.7)
            art.panel("light_flame", 0, -1.77, 9.37, 2.71, .79)
            for x in (-1.12, -.56, 0, .56, 1.12):
                art.box("Iron", x, -1.81, 9.71, .18, .12, 1.89)
            art.box("timber_oak", 0, -2.21, 9.61, 4.45, .17, .18)
            for x in (-1.93, -.91, 0, .91, 1.93):
                art.box("Iron", x, -2.21, 9.16, .11, .11, 1.09)
            for x in (-1.78, 1.78):
                art.pole("Iron", (x, -1.75, 7.41), (x, -2.22, 8.47), .133, sides=4)
                art.pole("timber_heartwood", (x, -1.65, 10.72),
                         (x + art.rng.uniform(-.46, .46), -1.8, art.rng.uniform(11.6, 13.5)), .181, .072, 4)
    art.box("Iron", 0, 0, 8.56, 4.73, 4.73, .34)
    art.box("Iron", 0, 0, 10.83, 4.38, 4.38, .28)
    art.pole("Tar", (0, 0, 10.92), (0, 0, 11.42), 1.93, 1.6, 8)
    art.pole("light_flame", (0, 0, 11.4), (0, 0, 11.47), 1.41, sides=8)


def lighthouse(art):
    # Split bedrock shelves with a wet tide line, below the dressed stone plinth.
    # The ledges follow the same fracture planes as the outcrop at their feet.
    def polar(a, r, z):
        return (math.cos(a)*r, math.sin(a)*r, z)

    ledges = []
    for i in range(26):
        theta = i * math.tau / 26
        r = art.rng.uniform(4.1, 8.7)
        rubble(art, math.cos(theta) * 9.12, math.sin(theta) * 9.12, -9.91, r, shoal=True)
        ridge = math.sin(3*theta) + .45*math.cos(7*theta)
        ledges.append([
            polar(theta, 11.3+.41*r, -11),
            polar(theta, 11+.34*r, -9.12+.31*ridge),
            polar(theta+.044, 8+.6*r, -8.75+.33*r+ridge),
            polar(theta-.041, 7+.28*r, -8.24+.31*r+ridge),
            polar(theta, 5.4+.34*r, -4.7+.2*r+.58*ridge),
            polar(theta, 4.1, -2.27),
        ])
    for i, q in enumerate(ledges):
        p = ledges[i-1]
        for k, stone in enumerate(("stone_wet", "stone_blue", "stone_ashlar",
                                   "stone_granite" if i % 4 else "stone_wet", "stone_blue")):
            art.face(stone, p[k], q[k], q[k+1], p[k+1])

    # One continuous tapered profile. Steps in the profile model the projecting
    # stone string courses, gallery soffit, lantern sill and rolled roof eaves.
    n = 24
    step = math.tau/n
    profile = [
        (5.8, -4, None), (4.77, .63, "stone_granite"), (4.93, .66, "stone_blue"),
        (4.93, .92, "stone_ashlar"), (4.29, 1.14, "stone_limestone"),
        (3.67, 8, "timber_whitewash"), (3.76, 8, "stone_wet"),
        (3.73, 8.24, "brick_clay"), (3.32, 12.79, "brick_rouge"),
        (3.3, 13, "brick_clay"), (3.18, 13, "stone_limestone"),
        (2.7, 18.52, "timber_whitewash"), (3.04, 18.62, "stone_limestone"),
        (3.04, 18.96, "stone_ashlar"), (2.75, 19, "stone_blue"),
        (2.75, 20.21, "stone_limestone"), (4.34, 20.21, "Iron"),
        (4.34, 20.49, "Tar"), (4.34, 20.61, "Pewter"), (2.76, 20.61, "Iron"),
        (2.76, 21.34, "Verdigris"), (2.84, 21.46, "Iron"), (2.65, 21.52, "Tar"),
        (2.65, 23.81, "light_hot"), (3.25, 23.94, "Tar"), (3.25, 24.16, "Iron"),
        (2.82, 24.32, "Verdigris"), (2.19, 25.31, "shingle_slate"),
        (1.07, 26.01, "Verdigris"), (.54, 26.09, "Pewter"),
        (.45, 26.52, "Iron"), (.14, 26.63, "Brass"), (.025, 27.4, "Iron")
    ]
    for i in range(n):
        a, b = i*step, (i+1)*step
        for (r, z, _), (s, h, finish) in zip(profile, profile[1:]):
            art.face(finish, polar(a,r,z), polar(b,r,z), polar(b,s,h), polar(a,s,h))
        for z, r, width in ((21.26, 4.15, .043), (21.95, 4.15, .076), (22.65, 2.69, .057)):
            art.pole("Iron", polar(a,r,z), polar(b,r,z), width, sides=4)
        art.pole("Iron", polar(a,4.15,20.6), polar(a,4.15,21.95), .059, sides=4)
        if i % 2 == 0:
            art.pole("Iron", polar(a,2.71,21.37), polar(a,2.71,23.94), .109, sides=5)
            art.pole("Iron", polar(a,2.72,18.82), polar(a,4.12,20.29), .176, .116, 4)
            art.pole("Iron", polar(a,2.8,24.31), polar(a,2.17,25.33), .055, sides=4)
        if i % 6 == 2:
            for z, radius in ((4.89,3.95), (10.5,3.54), (16,2.94)):
                # Rake the deep-set casement into the sloping wall.
                with art.local(polar(a+step/2, radius, z), a+step/2+math.pi/2):
                    art.box("stone_ashlar", 0, 0, 0, 1.18, .45, 2.08)
                    art.panel("Tar", 0, -.25, 0, .96, 1.78)
                    for x in (-.199,.199):
                        for h in (-.39,.39):
                            art.panel("WarmGlass" if z > 12 else "glass_sky", x, -.275, h, .324, .676)
                    art.box("stone_limestone", 0, -.07, -.99, 1.45, .68, .18)
                    art.box("stone_limestone", 0, -.01, 1.04, 1.36, .57, .27)


def packet_hull(art):
    """Strakes, rubbing wales and bulwarks follow a common sheer line."""
    stations = ((-1, .65), (-.84, .84), (-.61, .96), (-.32, 1), (-.08, 1),
                (.21, .94), (.44, .81), (.63, .63), (.79, .42), (.92, .22), (1, .047))
    profile = ((.4, -1.36, None), (.78, .22, "Tar"), (.85, .72, "timber_heartwood"),
               (.9, 1.13, "timber_oak"), (.94, 1.57, "timber_heartwood"),
               (.97, 1.94, "timber_oak"), (1.023, 2.05, "Iron"), (1.023, 2.3, "Tar"),
               (.99, 2.34, "timber_heartwood"), (1, 2.56, "timber_pine"),
               (1, 2.86, "timber_blue"), (1.014, 3.03, "Tar"))
    for s in (-1, 1):
        sections = []
        for t, breadth in stations:
            rise = 2.86 * (.39*t*t + .13*t)
            x, y = 12.4*t, 3.3*s*breadth
            sections.append([(x, y*width, z + rise*max(0, z)/3.03) for width, z, _ in profile])
        for a, b in zip(sections, sections[1:]):
            for i in range(1, len(profile)):
                points = (a[i-1], b[i-1], b[i], a[i])
                art.face(profile[i][2], *(points if s < 0 else reversed(points)))
            art.pole("Tar", a[-1], b[-1], .126, sides=5)
            (x,y,z), (u,v,w) = a[-1], b[-1]
            if s > 0:
                art.face("timber_oak", (x,-y,z), (u,-v,w), (u,v,w), (x,y,z))
            rail = (x,y,z+.72)
            art.pole("timber_heartwood", a[-1], rail, .083, sides=4)
            art.pole("timber_oak", rail, (u,v,w+.72), .076, sides=4)
        if s > 0:
            for k in (0, -1):
                section = sections[k]
                side = section + [(x, -y, z) for x,y,z in reversed(section)]
                art.face("timber_heartwood", *(side if k == -1 else reversed(side)))

    # Raised stern gallery with deep blue quarter boards and divided lights.
    art.box("timber_blue", -9.3, 0, 3.58, 5.87, 4.46, 2.08)
    art.box("timber_heartwood", -9.37, 0, 4.6, 6.21, 4.76, .24)
    art.box("timber_pine", -9.37, 0, 4.74, 6.01, 4.62, .076)
    for origin, rotation, count in (((-12.29,0,4.02), -math.pi/2, 5),
                                    ((-9.28,-2.24,4.02), 0, 7), ((-9.28,2.24,4.02), math.pi, 7)):
        with art.local(origin, rotation):
            length = count*.76+.19
            art.box("timber_oak", 0, 0, 0, length, .2, .99)
            for z in (-.46,.46):
                art.box("Brass", 0, -.125, z, length+.063, .13, .079)
            for i in range(count):
                x = (i-count//2)*.76
                art.panel("Tar", x, -.127, 0, .68, .82)
                for dx in (-.143,.143):
                    for dz in (-.18,.18):
                        art.panel("WarmGlass" if i % 3 else "glass_sky", x+dx, -.153, dz, .238, .313)


def sail(art, lo, hi, aft_lo, aft_hi, fullness):
    """Cut the cloth in gores. Both spars hold their edges under tension."""
    def point(t, h):
        def lerp(a, b):
            return a + (b-a)*h
        width = math.sin(math.pi*t)
        depth = math.sin(math.pi*h)
        x = lerp(lo[0],hi[0])*(1-t) + lerp(aft_lo[0],aft_hi[0])*t
        z = lerp(lo[1],hi[1])*(1-t) + lerp(aft_lo[1],aft_hi[1])*t
        y = fullness*depth*(width*(1.27-.45*h) + t*.28)
        return (x+.24*t*depth, y, z-.27*width*(1-h))

    def cloth(color, *points):
        art.face(color, *points)
        art.face(color, *reversed(points))

    rows = (0, .18, .39, .452, .68, .88, 1)
    for i in range(8):
        # A narrow bound seam takes the place of a strip of fabric, avoiding
        # depth conflicts on the distant, strongly curved canvas.
        left = [point(i/8, h) for h in rows]
        seam = [point((i+.069)/8, h) for h in rows]
        right = [point((i+1)/8, h) for h in rows]
        for j in range(1, len(rows)):
            cloth("burlap_khaki", left[j-1], left[j], seam[j], seam[j-1])
            cloth("burlap_hemp" if j == 3 else "burlap_sail", seam[j-1], seam[j], right[j], right[j-1])
            if i == 7:
                art.pole("burlap_hem", right[j-1], right[j], .047, sides=3)
        art.pole("burlap_hemp", left[0], right[0], .053, sides=3)


def schooner(art, topsail):
    """Two-mast coastal packet with slack canvas, ratlines and a long bowsprit."""
    packet_hull(art)
    art.pole("timber_oak", (7.9, 0, 3.52), (18.71, 0, 5.76), .247, .117, 7)
    art.pole("Iron", (12, 0, .31), (18.71, 0, 5.76), .054)
    for s in (-1, 1):
        art.pole("Char", (8.42, s*1.84, 3.82), (18.71, 0, 5.76), .051, sides=4)
    for x, height, boom in ((-2.95, 25.5, 9.54), (5.59, 21.2, 7.83)):
        art.pole("timber_heartwood", (x, 0, 2.68), (x, 0, height), .311, .093, 8)
        art.pole("Iron", (x, 0, height-2.1), (x - boom*.8, 0, height-4.1), .042, sides=4)
        z = height*.824
        art.pole("timber_oak", (x, -1.27, z), (x, 1.27, z), .111)
        art.pole("Tar", (x, 0, z-.45), (x, 0, z+.24), .241, .212)
        for s in (-1, 1):
            # Flag halyards over the spreaders and peak stays to each gaff.
            art.pole("Char", (x, s*1.27, z), (x, 0, height-.56), .044, sides=3)
            art.pole("Char", (x, s*1.27, z), (x+.7, s*2.2, 2.83), .042, sides=3)
        art.pole("Char", (x, 0, height-2.1), (x-boom*.41, 0, height-5.51), .051, sides=3)
        art.pole("Char", (x, 0, height-.48), (x-boom, 0, 5.83), .044, sides=3)
        if topsail and x < 0:
            sail(art, (x, height-6.86), (x, height-.47),
                 (x-boom*.764, height-4.1), (x-boom*.764, height-3.97), .71)
        if x < 0:
            # A weathered swallowtail flies from the truck of the mainmast.
            for sign in (-1, 1):
                edge = [(x,0,height-1.53), (x-1.56,.42,height-1.42),
                        (x-1.56,.42,height-.17), (x,0,height-.14)]
                art.face("Carmine", *edge[::sign])
                tip = (x-3.91,-.29,height-.63)
                art.face("Carmine", *(edge[1], (x-4.6,-.33,height-1.33), tip, edge[2])[::sign])
                art.face("Carmine", *(edge[2], tip, (x-4.3,-.32,height+.16))[::sign])
        art.pole("timber_oak", (x, 0, 5.38), (x-boom, 0, 5.83), .137)
        art.pole("timber_oak", (x, 0, height-7), (x-boom*.8, 0, height-4.1), .134, .102)
        sail(art, (x,5.38), (x,height-7), (x-boom,5.83), (x-boom*.8,height-4.1), boom*.187)
        beam = 2.822 if x < 0 else 2.12
        for s in (-1, 1):
            for dx in (-1.5, -.49, .49, 1.5):
                art.pole("Char", (x + dx, s*beam, 2.96), (x, 0, height*.82), .045, sides=4)
            for i in range(1, 14):
                t = i * .041
                y = s * 2.822 * (1-t)
                z = 2.96 * (1-t) + t * height*.82
                art.pole("Char", (x-1.5*(1-t), y, z), (x+1.5*(1-t), y, z), .033, sides=3)
    art.pole("Char", (-2.95, 0, 24), (5.59, 0, 20.5), .042)
    art.pole("Char", (5.59, 0, 20.5), (18.71, 0, 5.76), .049)
    sail(art, (6.14,5.091), (6.14,19.75), (17.9,5.737), (18.09,6.38), 1.41)


def coastal_spruce(art, h):
    """A bent leader and overlapping, torn boughs seen across the harbor."""
    rng = art.rng
    lean = .072*math.sin(h*7.3)
    art.pole("Bark", (0,0,-2.2), (lean*h,0,h), .019*h, .003*h, 4)
    # Preserve the original four whorls' draw order (six triples, six
    # shades). Each fan has a drooping base and a lighter pointed upper lip.
    for row in range(4):
        shoots = [(rng.uniform(-.027,.027), rng.uniform(.68,1.22), rng.uniform(-.67,.64))
                  for _ in range(6)]
        for i, (stagger, spread, depth) in enumerate(shoots):
            s = 1 if i % 2 else -1
            t = .172 + .032*(row*6+i) + stagger
            width = h * spread * (.25-.205*t)
            length = min(.157, 1-t)
            x = t*lean*h
            tip = (x+s*width, width*depth, h*t - width*(.46-.49*t))
            low = (x+s*width*.41, width*(depth*.4-.38), h*(t-.023)-.26*width)
            base = (x,0,h*(t-.037))
            high = (x+lean*h*length,0,h*(t+length))
            art.face(rng.choice(("Pine","Spruce")), *(low,tip,high)[::s])
            art.face("Pine", *(base,low,high)[::s])


def coastal_ridges(art):
    # Keep the macro contours of the four atmospheric layers. Subdivide
    # the skyline with crags and patches of tree cover on the near slopes.
    for i, color in enumerate(("Hollow", "Ridge", "Summit", "Ridge")):
        ring = []
        for j in range(96):
            a = j * math.tau / 96
            d = 152 * (1 + .28*i + art.rng.uniform(-.03,.03))
            h = 21 * (.47 + i*.38 + .31*math.sin(4*a+i*2.6)
                      + .112*math.cos(9*a+1.4*i) + art.rng.uniform(-.04,.04))
            ring.append((d*math.cos(a), d*math.sin(a), h))
        count = (12, 7, 5, 4)[i]
        for j, (x,y,z) in enumerate(ring):
            a,b,c = ring[j-1]
            foot = (.81*a,.81*b,-7)
            prev = (a,b,c)
            edge = (a*.998,b*.998,c+.74)
            for k in range(1,count+1):
                t = k/count
                u, v = a+(x-a)*t, b+(y-b)*t
                phase = j*47.57 + k*21.7 + i*11.23
                relief = (.34*math.sin(phase)+.24*math.cos(phase*7.3))/(i+1)
                q = (u,v,c+(z-c)*t + (relief if k < count else 0))
                art.face(color, foot, prev, q)
                if not i:
                    # A narrow band of wind-stunted trees along the crest.
                    # Keep their tips separate from the rock face below.
                    h = .35+.75*(.5+.5*math.cos(phase*2.7))+.21*math.sin(phase)
                    tip = (u*.998,v*.998,q[2]+(h if k < count else .74))
                    art.face("Pine", prev, edge, tip, q)
                    edge = tip
                prev = q
            art.face(color, foot, prev, (.81*x,.81*y,-7))


def headland(art, x, y):
    # Eroded granite rises in offset terraces. Keep the low channel directly
    # ahead of the harbor mouth clear of the schooner's bowsprit.
    rng = art.rng
    length = rng.uniform(19, 28)
    height = rng.uniform(9, 17)
    for j in range(-5, 6):
        t = j / 5
        px = x + length * t
        py = y + 4.3 * math.sin(5*t)
        h = height * (1 - .83 * t*t) * rng.uniform(.71, 1.12)
        radius = rng.uniform(5, 8.8)
        ring = []
        for k in range(8):
            a = (k+rng.uniform(-.17, .17))*math.pi/4
            r = radius * rng.uniform(.65, 1.27)
            dx, dy = math.cos(a)*r, math.sin(a)*r
            foot = (px + 1.49*dx, py + 1.53*dy, -6)
            ledge = (px + 1.19*dx, py + 1.13*dy, h * rng.uniform(.24,.57) - 2.6)
            split = math.sin(px*.47+py*.21+k*1.76)
            lip = (px+dx, py+dy, h + .23*dx - .31*dy + 1.17*split)
            spur = (px+dx*(1.22+.167*split), py+dy*(1.21+.11*split),
                    ledge[2]*.38+lip[2]*.62+split)
            ring.append((foot, ledge, spur, lip))
        for k, (p,q,s,r) in enumerate(ring):
            u,v,t,w = ring[k-1]
            art.face("stone_wet", u,p,q,v)
            art.face(rng.choice(("stone_granite", "stone_blue")), v,q,s,t)
            art.face("stone_ashlar" if k % 3 else "stone_granite", t,s,r,w)
            art.face("Hollow", w,r,(px,py,h+2))
        for _ in range(5):
            rubble(art, px+rng.uniform(-5,5), py-radius*rng.uniform(1,1.39), -5.38, rng.uniform(3,8))
        if abs(j) < 5:
            for _ in range(3):
                dx, dy = rng.uniform(-3,3), rng.uniform(-1,2)
                with art.local((px+dx, py+dy, h-.42)):
                    coastal_spruce(art, rng.uniform(5.5,12.5))
    for _ in range(27):
        u = rng.uniform(-length, length)
        rubble(art, x+u, y-rng.uniform(7,18), -5.54, rng.uniform(1.22,5.9), shoal=True)


def coastline(art):
    for x, y, a in ((-14, 88, -.273), (95, 22, 1.769), (32, -82, 2.836)):
        with art.local((x, y, -4.75), a):
            schooner(art, topsail=x < 0)
    for i in range(4):
        with art.local((0, 0, 0), math.pi * i / 2):
            # Foam follows rocks beneath the sloping base of the sea wall.
            for j in range(46):
                x = art.rng.uniform(-51, 51)
                y = art.rng.uniform(51, 63) + max(0, 17 - abs(x))
                r = art.rng.uniform(1.14, 4.68)
                rubble(art, x, y, -5.04, r, shoal=True)
                for k in range(5):
                    angle = art.rng.uniform(0, math.tau)
                    a = x + r * math.cos(angle)
                    b = y + r * math.sin(angle)
                    art.face("Foam", (a, b, -4.731), (a+r*.48, b+.084, -4.728),
                             (a+r*.31, b+.317, -4.669), (a-.14, b+.21, -4.72))
            headland(art, -52, 125)
            headland(art, 45, 120)
    coastal_ridges(art)
    art.flush("AtlanticHeadlands")


def siege_works(art):
    # Weathered brass and iron inlaid into the firing pedestal, flush to the
    # walking surface. Two opposed vanes emphasize the launch axis.
    def point(theta, r, z=.168):
        return (math.cos(theta) * r, math.sin(theta) * r, z)
    for i in range(64):
        a, b = i * math.tau / 64, (i+1) * math.tau / 64
        for r, w, color in ((5.21, .184, "Iron"), (4.99, .057, "Brass"), (4.23, .076, "Iron")):
            art.face(color, point(a,r), point(a,r+w), point(b,r+w), point(b,r))
        if i % 2 == 0:
            art.face("Brass", point(a, 4.42), point(a, 4.91), point(a+.021, 4.91), point(a+.021,4.42))
        if i % 8 == 0:
            art.face("Brass", point(a-.059, 1.461), point(a, 4.197), point(a, 1.382))
            art.face("Iron", point(a, 1.382), point(a, 4.197), point(a+.059,1.461))
    for s in (-1, 1):
        with art.local((4.51*s, 17.959, 0), .031*s):
            art.sandbags(5, 4)
            art.rubble_trail(4.5, 73)
        with art.local((4.36*s, 21.08, 0), math.pi):
            art.sandbags(4, 3)
        with art.local((s*24, -21.72, 0), math.pi):
            art.sandbags(4, 3)
        # Loose spokes and a wheel dragged from the burning powder wagons.
        with art.local((s*25.9, 19.98, .613), .939):
            art.wheel()
            art.cask(.93, 0, -.613)
            art.cask(.24, -1.17, -.613)
            art.box("timber_oak", -.61, .31, -.48, 1.63, .143, .221)
            for j in range(8):
                art.pole("timber_heartwood", (-.58, -.71, -.571), (art.rng.uniform(-1.61, .38),
                         art.rng.uniform(.51, 1.41), art.rng.uniform(-.58, .09)), .057, .024, 4)
        art.streetlamp(9.48*s, 42)
        with art.local((6.61*s, 41.84, 0)):
            art.sandbags(4, 3)
        art.cask(12.34*s, 41.621, 0)
        art.cask(13.32*s, 41.38, 0)
    for i in range(4):
        with art.local((0, 0, 0), i*math.pi/2):
            for x in (-10, -3.22, 3.22, 10):
                with art.local((x, 41.106, 0)):
                    art.rubble_trail(3.85, 44)
                for dx in (-.671, .671):
                    art.box("Iron", x+dx, 42.219, 2.203, .096, .332, 1.443)
                    for z in (1.64, 2.88):
                        art.pole("Pewter", (x+dx, 42.12, z), (x+dx, 42.01, z), .077)
            for x in (-6.61, 0, 6.61):
                with art.local((x, 42.114, 0)):
                    for j in range(6):
                        art.shot_damage(art.rng.uniform(-.52,.52), art.rng.uniform(.926,3.81), art.rng.uniform(.03,.178))
    art.flush("PedestalAndSiegeWorks")


def rubble(art, x, y, z, r, *, shoal=False):
    """Angular chunks of split granite, with a narrow broken edge along the upper face."""
    mat = art.rng.choice(["stone_wet", "stone_granite", "stone_blue", "stone_ashlar"])
    ring = []
    for i in range(6):
        a = (i + art.rng.uniform(-.29, .29)) * math.pi / 3
        length = art.rng.uniform(.72, 1.12) * r
        ring.append((math.cos(a) * length, math.sin(a) * length))
    h = r * art.rng.uniform(.31, .83)
    base = [(x+dx, y+dy, z-.28*r) for dx, dy in ring]
    if shoal and r > 2:
        # A flaked upper edge follows the grain of the rock. A sloping band
        # of tide-dark stone surrounds each outcrop directly in the breakers.
        tilt = math.sin(x*.36 + y*.17)
        lip, cap = [], []
        for i, (dx, dy) in enumerate(ring):
            shear = math.sin(i*5+x)
            u, v = dx+.17*tilt*dy, dy*(.78+.14*tilt)
            top = z+h+.19*u-.13*tilt*v+.081*r*shear
            lip.append((x+.94*u, y+.94*v, z+.37*(top-z)))
            cap.append((x+.68*u, y+.68*v, top))
        peak = (x+.19*tilt*r, y-.11*r, z+h+.089*r)
        for i in range(6):
            j = i-1
            art.face("stone_wet", base[j], base[i], lip[i], lip[j])
            art.face("stone_blue" if i % 3 else mat, lip[j], lip[i], cap[i], cap[j])
            art.face(mat if i != 4 else "stone_granite", cap[j], cap[i], peak)
    else:
        crown = [(x + dx * .73, y + dy * .73, z + h + .22 * dx) for dx, dy in ring]
        for i in range(6):
            art.face(mat, base[i-1], base[i], crown[i], crown[i-1])
        art.face(mat, *crown)


def shattered_cover(art, s):
    for row in range(5):
        start = 2.25
        while start < 6.7:
            size = min(6.75 - start, art.rng.uniform(.66, 1.14))
            if size < .095:
                break
            for edge in [-1, 1]:
                color = art.rng.choice(["stone_wet", "stone_blue", "stone_granite"])
                art.box(color, s * (start + size * .5), 19.5 + 1.11 * edge, .204 + .4 * row,
                        size - .038, art.rng.uniform(.067, .22), .365)
            start += size
    for _ in range(114):
        x, y = s * art.rng.uniform(1.99, 7.3), art.rng.uniform(17.12, 21.54)
        on_wall = 2.25 < abs(x) < 6.71 and 18.49 < y < 20.53
        r = art.rng.uniform(.086, .52)
        rubble(art, x, y, 1.98 if on_wall else -.02, r)
    # Timber splinters and scorched iron, heaped around the outer ends of cover.
    origin = 7.31 * s
    for _ in range(57):
        x, y = art.rng.uniform(-1, 1), art.rng.uniform(-1.23, 1.38)
        r = art.rng.uniform(.11, .64)
        rubble(art, origin + x, 19.31 + y, max(0, .52 - x * x - y * y * .57), r)
    for i in range(11):
        base = (origin + s * art.rng.uniform(.41, 1.56), 19.4 + art.rng.uniform(-1.32, 1.1), .04)
        tip = (origin - s * art.rng.uniform(.24, .87), 19.4 + art.rng.uniform(-1.1, .97), art.rng.uniform(.59, 1.85))
        art.pole("timber_heartwood" if i % 3 else "Iron", base, tip, art.rng.uniform(.097, .192), .046, 4)
    art.pole("light_flame", (origin, 19.4, .48), (origin, 19.4, .69), .49, .318)


def dress_bastion(art):
    for i in range(4):
        with art.local((0, 0, 0), i * math.pi / 2):
            art.box("stone_blue", 0, 44, .47, 28.41, 3.61, .94)
            for x in (-13.1, -6.6, 0, 6.6, 13.1):
                art.box("stone_wet", x, 44, 2, 1.42, 3.68, 4.02)
                art.box("stone_ashlar", x, 44, 4.08, 1.73, 3.86, .26)
                if x in (-6.6, 13.1):
                    art.box("stone_granite", x, 44, 4.59, 1.54, 2.81, .79)
                    art.box("stone_ashlar", x, 44, 5.02, 1.75, 2.93, .15)
                    art.banner(x, 42.03, 4.81)
                else:
                    for _ in range(8):
                        rubble(art, x + art.rng.uniform(-.61, .61), 44, 4.14, art.rng.uniform(.21, .59))
            for x in (-10, -3.22, 3.22, 10):
                art.box("Tar", x, 42.43, 2.21, 2.12, .24, 1.38)
                art.box("stone_granite", x, 42.32, 2.94, 2.63, .51, .27)
                art.pole("Pewter", (x, 42.34, 2.18), (x, 42.04, 2.18), .55, .46, 10)
                art.pole("Tar", (x, 42.01, 2.18), (x, 41.97, 2.18), .34, sides=10)
            for k in range(-11, 12):
                art.box("stone_grout", k * 1.1, 44, 4.015, 1.06, 3.31, .17)
            for s in (-1, 1):
                art.pole("timber_heartwood", (s * 12.8, 44, 4.12), (s * 13.1, 44, 7.8), .117, .071)
                art.pole("Iron", (s * 10.46, 43.4, 4.06), (s * 13.1, 44, 7.25), .025)
                art.pole("Iron", (s * 13.45, 42.76, 4.12), (s * 13.1, 44, 7.25), .025)
            art.box("stone_blue", 0, 47.8, -2.5, 95.97, .34, 4.87)
            with art.local((0, 0, 0), math.pi / 4):
                art.box("stone_granite", 0, 45.86, -2.83, 92, .41, 5.27)
            # Crosswinds, far rocky coastline and two tiers of broken wave crests.
            for _ in range(34):
                x, y = art.rng.uniform(-100, 100), art.rng.uniform(114, 151)
                rubble(art, x, y, -6.2, art.rng.uniform(4.4, 11.8))
            for _ in range(78):
                x, y = art.rng.uniform(-90, 90), art.rng.uniform(44, 112)
                art.face("Pewter", (x, y, -4.73), (x + art.rng.uniform(.8, 5), y + .07, -4.73), (x + .65, y + .42, -4.49))
    with art.local((-61, 97, 5)):
        lighthouse(art)
    art.flush("AtlanticBastions")
    for s in (-1, 1):
        shattered_cover(art, s)
        for i in range(55):
            x, y = s * art.rng.uniform(5, 46), art.rng.uniform(-44, 44)
            for _ in range(6):
                rubble(art, x + art.rng.uniform(-1, 1), y + art.rng.uniform(-1, 1), -.026, art.rng.uniform(.082, .37))
        for y in (-14, 12):
            x = 14 * s
            art.pole("stone_blue", (x, y, 0), (x, y, 1.13), .79, .38, 8)
            art.pole("Iron", (x, y, 1.13), (x, y, 1.84), .41, .83, 8)
            art.pole("light_flame", (x, y, 1.84), (x, y, 1.89), .76, sides=8)
        for x, y in ((24 * s, -24), (26 * s, 22)):
            with art.local((x, y, 0)):
                tower(art)
    art.flush("BurningWatchtowers")
    coastline(art)
    siege_works(art)


def build_coastal_star_fort():
    clear_scene()
    mat_granite = make_mat("cobble_granite", (0.145, 0.16, 0.18, 1.0))
    mat_parapet = material("stone_granite")
    mat_pedestal = material("stone_ashlar")
    mat_timber = material("timber_heartwood")
    mat_sea = make_mat("water_atlantic", (0.018, 0.064, 0.108, 1.0))
    mat_rubble = material("stone_wet")

    # Dark stormy Atlantic sea below the granite seawall
    add_box("StormAtlanticSea", (0.0, 0.0, -5.0), (620.0, 620.0, 0.5), mat_sea)

    # Wide walkable star-fort bastion terrace (96m x 96m core + wide diamond star wings)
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

    # Keep only the original watchtower geometry collidable.
    for tx, ty in [(-24.0, -24.0), (24.0, -24.0), (-26.0, 22.0), (26.0, 22.0)]:
        add_box(f"Watchtower_{int(tx)}_{int(ty)}", (tx, ty, 5.5), (3.4, 3.4, 11.0), mat_timber, "cuboid")
    dress_bastion(Scenery(1783))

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
