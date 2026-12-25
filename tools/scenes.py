# blender -b -P make.py -- <scene> <wide|tall> <out.png> [samples] [scale%]
import bpy, bmesh, math, random, sys
from mathutils import Vector
which, shape, out, *rest = sys.argv[sys.argv.index('--')+1:]
samples = int(rest[0]) if rest else 96
scale = int(rest[1]) if len(rest) > 1 else 100
tall = shape == 'tall'
bpy.ops.wm.read_factory_settings(use_empty=True)
S = bpy.context.scene
S.render.engine = 'CYCLES'
try:
    pr = bpy.context.preferences.addons['cycles'].preferences
    for kind in ('OPTIX', 'CUDA'):
        try:
            pr.compute_device_type = kind; pr.get_devices(); break
        except Exception: pass
    for d in pr.devices: d.use = True
    S.cycles.device = 'GPU'
except Exception as e: print('gpu', e)
S.cycles.samples = samples; S.cycles.use_denoising = True
S.cycles.max_bounces = 8
S.render.resolution_x, S.render.resolution_y = (1080, 2280) if tall else (2048, 1280)
S.render.resolution_percentage = scale
S.view_settings.view_transform = 'AgX'
S.view_settings.look = 'AgX - Medium High Contrast'
S.render.image_settings.file_format = 'PNG'
S.render.filepath = out
rnd = random.Random(5)

def node(mat, kind, **kw):
    n = mat.node_tree.nodes.new(kind)
    for k, v in kw.items(): setattr(n, k, v)
    return n
def mat(name, color, rough=.5, metal=0, emit=None, power=0, trans=0, ior=1.45, coat=0):
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes['Principled BSDF']
    b.inputs['Base Color'].default_value = (*color, 1)
    b.inputs['Roughness'].default_value = rough; b.inputs['Metallic'].default_value = metal
    b.inputs['Transmission Weight'].default_value = trans; b.inputs['IOR'].default_value = ior
    b.inputs['Coat Weight'].default_value = coat
    if emit: b.inputs['Emission Color'].default_value = (*emit, 1); b.inputs['Emission Strength'].default_value = power
    return m
def add(obj, *mats):
    for m in mats: obj.data.materials.append(m)
    return obj
def smooth(o, angle=None):
    for f in o.data.polygons: f.use_smooth = True
    return o
def bevel(o, w, seg=4):
    b = o.modifiers.new('b', 'BEVEL'); b.width = w; b.segments = seg; b.limit_method = 'ANGLE'; return o

# --- sky
W = bpy.data.worlds.new('w'); S.world = W; W.use_nodes = True
nt = W.node_tree; bg = nt.nodes['Background']
geo = nt.nodes.new('ShaderNodeTexCoord'); sep = nt.nodes.new('ShaderNodeSeparateXYZ'); ramp = nt.nodes.new('ShaderNodeValToRGB')
nt.links.new(geo.outputs['Generated'], sep.inputs[0]); nt.links.new(sep.outputs['Z'], ramp.inputs[0])
SKY = {'hello': [(0,(.10,.30,.36)),(.10,(.035,.13,.21)),(.35,(.010,.030,.080)),(1,(.003,.006,.022))],
       'together': [(0,(.50,.22,.26)),(.09,(.22,.10,.24)),(.32,(.030,.030,.110)),(1,(.004,.006,.030))],
       'private': [(0,(.06,.32,.27)),(.12,(.022,.13,.16)),(.38,(.007,.028,.060)),(1,(.002,.006,.018))]}[which]
el = ramp.color_ramp.elements
while len(el) < len(SKY): el.new(.5)
for e, (p, c) in zip(el, SKY): e.position = p; e.color = (*c, 1)
noise = nt.nodes.new('ShaderNodeTexVoronoi'); noise.feature = 'F1'; noise.inputs['Scale'].default_value = 170
nt.links.new(geo.outputs['Generated'], noise.inputs['Vector'])
st = nt.nodes.new('ShaderNodeMapRange'); st.inputs['From Min'].default_value = .075; st.inputs['From Max'].default_value = .02
nt.links.new(noise.outputs['Distance'], st.inputs['Value'])
pick = nt.nodes.new('ShaderNodeSeparateColor'); nt.links.new(noise.outputs['Color'], pick.inputs[0])
pw = nt.nodes.new('ShaderNodeMath'); pw.operation = 'POWER'; pw.inputs[1].default_value = 5; nt.links.new(pick.outputs[0], pw.inputs[0])
mu = nt.nodes.new('ShaderNodeMath'); mu.operation = 'MULTIPLY'; nt.links.new(st.outputs[0], mu.inputs[0]); nt.links.new(pw.outputs[0], mu.inputs[1])
hi = nt.nodes.new('ShaderNodeMapRange'); hi.inputs['From Min'].default_value = .05; hi.inputs['From Max'].default_value = .3; nt.links.new(sep.outputs['Z'], hi.inputs['Value'])
m2 = nt.nodes.new('ShaderNodeMath'); m2.operation = 'MULTIPLY'; nt.links.new(mu.outputs[0], m2.inputs[0]); nt.links.new(hi.outputs[0], m2.inputs[1])
m3 = nt.nodes.new('ShaderNodeMath'); m3.operation = 'MULTIPLY'; m3.inputs[1].default_value = 5; nt.links.new(m2.outputs[0], m3.inputs[0])
ad = nt.nodes.new('ShaderNodeMix'); ad.data_type = 'RGBA'; ad.blend_type = 'ADD'; ad.inputs['Factor'].default_value = 1
nt.links.new(ramp.outputs[0], ad.inputs[6])
gr = nt.nodes.new('ShaderNodeCombineColor')
for i in range(3): nt.links.new(m3.outputs[0], gr.inputs[i])
nt.links.new(gr.outputs[0], ad.inputs[7]); nt.links.new(ad.outputs[2], bg.inputs['Color'])
bg.inputs['Strength'].default_value = 1.0

# --- water
bpy.ops.mesh.primitive_plane_add(size=600, location=(0, 200, 0)); sea = bpy.context.object
m = mat('sea', (.004, .020, .030), rough=.06, ior=1.33); nt = m.node_tree
nz = node(m, 'ShaderNodeTexNoise'); nz.inputs['Scale'].default_value = 1.3; nz.inputs['Detail'].default_value = 5; nz.inputs['Roughness'].default_value = .5
mp = node(m, 'ShaderNodeMapping'); mp.inputs['Scale'].default_value = (.55, 1.5, 1)
tc = node(m, 'ShaderNodeTexCoord'); nt.links.new(tc.outputs['Object'], mp.inputs[0]); nt.links.new(mp.outputs[0], nz.inputs['Vector'])
bu = node(m, 'ShaderNodeBump'); bu.inputs['Strength'].default_value = .16; bu.inputs['Distance'].default_value = .35
nt.links.new(nz.outputs['Fac'], bu.inputs['Height']); nt.links.new(bu.outputs[0], nt.nodes['Principled BSDF'].inputs['Normal'])
add(sea, m)

# --- moon with a halo
def moon(x, y, z, r, color, power):
    bpy.ops.mesh.primitive_uv_sphere_add(radius=r, location=(x, y, z), segments=64, ring_count=32); o = smooth(bpy.context.object)
    m = mat('moon', (0, 0, 0), emit=color, power=power); nt = m.node_tree
    n = node(m, 'ShaderNodeTexNoise'); n.inputs['Scale'].default_value = 1.8 ; n.inputs['Detail'].default_value = 6
    r1 = node(m, 'ShaderNodeMapRange'); r1.inputs['From Min'].default_value = .35; r1.inputs['From Max'].default_value = .65; r1.inputs['To Min'].default_value = power * .55; r1.inputs['To Max'].default_value = power
    t = node(m, 'ShaderNodeTexCoord'); nt.links.new(t.outputs['Generated'], n.inputs['Vector']); nt.links.new(n.outputs['Fac'], r1.inputs['Value'])
    nt.links.new(r1.outputs[0], nt.nodes['Principled BSDF'].inputs['Emission Strength']); add(o, m)
    bpy.ops.mesh.primitive_circle_add(radius=r * 5, location=(x, y + r + 1, z), rotation=(math.pi / 2, 0, 0), fill_type='NGON', vertices=64); h = bpy.context.object
    g = bpy.data.materials.new('halo'); g.use_nodes = True; nt = g.node_tree; nt.nodes.clear()
    o1 = nt.nodes.new('ShaderNodeOutputMaterial'); mix = nt.nodes.new('ShaderNodeMixShader'); em = nt.nodes.new('ShaderNodeEmission'); tr = nt.nodes.new('ShaderNodeBsdfTransparent')
    em.inputs[0].default_value = (*color, 1); em.inputs[1].default_value = 1.1
    tcg = nt.nodes.new('ShaderNodeTexCoord'); gt = nt.nodes.new('ShaderNodeTexGradient'); gt.gradient_type = 'SPHERICAL'; ma = nt.nodes.new('ShaderNodeMapping')
    ma.inputs['Scale'].default_value = (1 / (r * 5),) * 3
    nt.links.new(tcg.outputs['Object'], ma.inputs[0]); nt.links.new(ma.outputs[0], gt.inputs[0])
    po = nt.nodes.new('ShaderNodeMath'); po.operation = 'POWER'; po.inputs[1].default_value = 3.2; nt.links.new(gt.outputs['Fac'], po.inputs[0])
    mm = nt.nodes.new('ShaderNodeMath'); mm.operation = 'MULTIPLY'; mm.inputs[1].default_value = .55; nt.links.new(po.outputs[0], mm.inputs[0])
    nt.links.new(mm.outputs[0], mix.inputs[0]); nt.links.new(tr.outputs[0], mix.inputs[1]); nt.links.new(em.outputs[0], mix.inputs[2]); nt.links.new(mix.outputs[0], o1.inputs[0])
    add(h, g); return o

# --- mountains, one range behind the other, paler with distance
def range_(y, high, color, seed, wide=260, base=-1):
    r = random.Random(seed); n = 150; v = []; f = []
    ph = [(r.uniform(.02, .3), r.uniform(0, 7), r.uniform(.2, 1)) for _ in range(9)]
    for i in range(n + 1):
        x = -wide / 2 + wide * i / n
        h = sum(math.sin(x * a + b) * c / (1 + a * 9) for a, b, c in ph)
        h = max(0, (h + .9) * high * .55 + r.uniform(-.05, .05) * high)
        v += [(x, y, base), (x, y + r.uniform(-1, 1), h)]
        if i: f.append((2 * i - 2, 2 * i, 2 * i + 1, 2 * i - 1))
    me = bpy.data.meshes.new('r'); me.from_pydata(v, [], f); o = bpy.data.objects.new('r', me); S.collection.objects.link(o)
    add(o, mat('r', (0, 0, 0), rough=1, emit=color, power=1)); return o

# --- the lantern: a speech bubble with a warm light inside
def bubble_mesh(name, w, h, d, round_=.42, tail=True, side=1):
    bm = bmesh.new(); pts = []
    r = min(w, h) * round_; n = 10
    for cx, cz, a0 in ((w/2-r, h/2-r, 0), (-w/2+r, h/2-r, 90), (-w/2+r, -h/2+r, 180), (w/2-r, -h/2+r, 270)):
        for i in range(n + 1):
            a = math.radians(a0 + 90 * i / n); pts.append((cx + r * math.cos(a), cz + r * math.sin(a)))
            if tail and a0 == 180 and i == n:
                pts += [(-w*.24, -h/2), (-w*.36, -h/2 - h*.26), (-w*.08, -h/2)]
    vs = [bm.verts.new((x * side, -d / 2, z)) for x, z in pts]
    face = bm.faces.new(vs); ex = bmesh.ops.extrude_face_region(bm, geom=[face])
    for v in ex['geom']:
        if isinstance(v, bmesh.types.BMVert): v.co.y += d
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    o = bpy.data.objects.new(name, me); S.collection.objects.link(o)
    b = bevel(o, d * .36, 6); smooth(o); return o
def lantern(x, y, z, s, color, power, side=1, turn=0, tilt=0, light=True):
    o = bubble_mesh('l', 1.5 * s, 1.05 * s, .62 * s, side=side)
    m = mat('paper', color, rough=.35, emit=color, power=power, coat=.5); nt = m.node_tree
    # Brighter in the middle, like a candle behind paper.
    lw = node(m, 'ShaderNodeLayerWeight'); lw.inputs[0].default_value = .35
    mr = node(m, 'ShaderNodeMapRange'); mr.inputs['To Min'].default_value = power * .95; mr.inputs['To Max'].default_value = power * .22
    nt.links.new(lw.outputs['Facing'], mr.inputs['Value']); nt.links.new(mr.outputs[0], nt.nodes['Principled BSDF'].inputs['Emission Strength'])
    add(o, m); o.location = (x, y, z); o.rotation_euler = (tilt, tilt * .5, turn)
    if light:
        l = bpy.data.lights.new('l', 'POINT'); l.energy = 16 * s * s * power; l.color = color; l.shadow_soft_size = .5 * s
        lo = bpy.data.objects.new('l', l); lo.location = (x, y - .6 * s, z + .1); S.collection.objects.link(lo)
    # Three quiet dots, as while somebody writes.
    dm = mat('dot', (1, 1, 1), emit=(1, 1, 1), power=1.2)
    for i in (-1, 0, 1):
        bpy.ops.mesh.primitive_uv_sphere_add(radius=.082 * s, location=(i * .33 * s, -.31 * s, .02 * s)); d = smooth(bpy.context.object); d.scale.y = .35; add(d, dm); d.parent = o
    return o

WARM, TEAL, ROSE, BLUE, VIOLET = (1, .30, .05), (.03, .62, .46), (1, .12, .20), (.06, .28, 1), (.32, .14, 1)

def house(x, y, z, s, wall, roof, turn=0):
    root = bpy.data.objects.new('h', None); S.collection.objects.link(root)
    def box(size, at, m, bev=.02):
        bpy.ops.mesh.primitive_cube_add(size=1, location=at); o = bpy.context.object; o.scale = size; bpy.ops.object.transform_apply(location=False, scale=True)
        bevel(o, bev, 3); add(o, m); o.parent = root; return o
    wm, rm, lm = mat('wall', wall, .8), mat('roof', roof, .7), mat('win', (1, .6, .25), emit=(1, .55, .2), power=9)
    box((1.5, 1.2, 1), (0, 0, .5), wm)
    me = bpy.data.meshes.new('roof'); a, b, h = .95, .78, .72
    me.from_pydata([(-a,-b,1),(a,-b,1),(a,b,1),(-a,b,1),(-a,0,1+h),(a,0,1+h)], [], [(0,1,5,4),(2,3,4,5),(0,4,3),(1,2,5),(0,3,2,1)])
    r = bpy.data.objects.new('roof', me); S.collection.objects.link(r); bevel(r, .04, 3); add(r, rm); r.parent = root
    box((.2, .2, .6), (.45, .2, 1.55), wm)
    for wx in (-.42, .42): box((.3, .04, .36), (wx, -.61, .58), lm, .01)
    box((.26, .04, .52), (0, -.61, .27), mat('door', (.10, .05, .03), .6), .01)
    root.location = (x, y, z); root.scale = (s,) * 3; root.rotation_euler = (0, 0, turn)
    l = bpy.data.lights.new('w', 'POINT'); l.energy = 45 * s * s; l.color = (1, .55, .22); l.shadow_soft_size = .2
    lo = bpy.data.objects.new('w', l); lo.location = Vector((x, y, z)) + Vector((math.sin(turn) * 1.1 * s, -math.cos(turn) * 1.1 * s, .55 * s)); S.collection.objects.link(lo)
    return root

def island(x, y, r, h, seed, green=(.030, .085, .060)):
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=5, radius=1, location=(x, y, -.12)); o = bpy.context.object
    rr = random.Random(seed); ph = [(rr.uniform(1.5, 5), rr.uniform(0, 6), rr.uniform(0, 6)) for _ in range(5)]
    for v in o.data.vertices:
        a = math.atan2(v.co.y, v.co.x); k = 1 + sum(math.sin(a * round(f) + p) * .05 for f, p, _ in ph)
        n = sum(math.sin(v.co.x * f * 2 + p) * math.cos(v.co.y * f * 2 + q) for f, p, q in ph) * .03
        v.co = (v.co.x * r * k, v.co.y * r * .8 * k, (max(v.co.z, -.2) ** 1 if v.co.z < 0 else v.co.z ** .8) * h + n * h)
    smooth(o); add(o, mat('grass', green, .95)); return o
def pine(x, y, z, s, color=(.018, .075, .060)):
    m = mat('pine', color, .9)
    bpy.ops.mesh.primitive_cylinder_add(radius=.07 * s, depth=.5 * s, location=(x, y, z + .2 * s)); add(bpy.context.object, mat('trunk', (.05, .03, .02), .9))
    for i, (r, h) in enumerate(((.62, .8), (.48, .72), (.32, .62))):
        bpy.ops.mesh.primitive_cone_add(vertices=11, radius1=r * s, radius2=.02, depth=h * s, location=(x, y, z + (.7 + i * .42) * s), rotation=(0, 0, i * .5)); bevel(bpy.context.object, .03 * s, 2); add(bpy.context.object, m)
def rock(x, y, s, seed):
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2, radius=s, location=(x, y, 0)); o = bpy.context.object; r = random.Random(seed)
    for v in o.data.vertices: v.co *= r.uniform(.78, 1.12)
    o.scale.z = .6; bevel(o, .05 * s, 2); add(o, mat('rock', (.05, .065, .075), .85))

def light(kind, at, energy, color, size=5, aim=(0, 8, 1)):
    l = bpy.data.lights.new('k', kind); l.energy = energy; l.color = color
    if kind == 'AREA': l.size = size
    o = bpy.data.objects.new('k', l); o.location = at; S.collection.objects.link(o)
    o.rotation_euler = (Vector(aim) - Vector(at)).to_track_quat('-Z', 'Y').to_euler(); return o

cam = bpy.data.cameras.new('c'); co = bpy.data.objects.new('c', cam); S.collection.objects.link(co); S.camera = co
def look(at, to, lens):
    co.location = at; co.rotation_euler = (Vector(to) - Vector(at)).to_track_quat('-Z', 'Y').to_euler(); cam.lens = lens
    cam.sensor_fit = 'VERTICAL' if tall else 'HORIZONTAL'; cam.sensor_height = 36 if tall else 24

if which == 'hello':
    moon(7 if not tall else 6, 170, 24 if not tall else 40, 8, (.80, .95, 1), 2.6)
    range_(150, 26, (.022, .085, .115), 3); range_(105, 15, (.011, .046, .068), 8); range_(75, 7.5, (.005, .022, .036), 21)
    big = [(-2.3, 9.5, .62, 1.55, WARM, 2.6, 1, .22), (2.6, 11.5, .60, 1.45, TEAL, 2.0, -1, -.25)] if not tall else [(-.95, 10, .62, 1.35, WARM, 2.6, 1, .22), (1.25, 13, .60, 1.35, TEAL, 2.0, -1, -.25)]
    for x, y, z, s, c, p, side, t in big: lantern(x, y, z + .15, s, c, p, side, t, .04)
    # All the others drift away and rise.
    for i in range(26):
        y = rnd.uniform(17, 85); spread = y * (.62 if not tall else .26)
        up = rnd.random() < .45
        lantern(rnd.uniform(-spread, spread), y, rnd.uniform(5, 26) * y / 85 + 2 if up else .55, rnd.uniform(.9, 1.4), rnd.choice((WARM, WARM, TEAL, ROSE, BLUE, VIOLET)), rnd.uniform(1.6, 2.6), rnd.choice((1, -1)), rnd.uniform(-.5, .5), rnd.uniform(-.05, .08), y < 45)
    light('AREA', (-14, 0, 20), 1200, (.55, .8, 1), 14)
    look((0, -3.5, 2.5), (0, 14, -.55 if not tall else -1.5), 34 if not tall else 38)
if which == 'together':
    moon(-15 if not tall else -5, 170, 35 if not tall else 46, 7.5, (1, .86, .72), 2.4)
    range_(150, 24, (.110, .050, .100), 11); range_(105, 14, (.055, .028, .075), 14); range_(78, 7, (.020, .014, .042), 27)
    X, Y = (6.2, 17) if not tall else (3.1, 21)
    for k, (x, wall, roof) in enumerate(((-X, (.60, .46, .36), (.32, .06, .05)), (X, (.42, .50, .58), (.05, .15, .28)))):
        island(x, Y, 4.0 if not tall else 2.7, 1.05, 4 + k)
        house(x + (-.3 if k == 0 else .3), Y - .4, .86, 1.45 if not tall else 1.15, wall, roof, (.38 if k == 0 else -.38))
        for i in range(6):
            a = rnd.uniform(.3, 2.9); r = (3.2 if not tall else 2.1) * rnd.uniform(.55, .85)
            pine(x + r * math.cos(a), Y + .8 + r * .6 * math.sin(a), .35 + rnd.uniform(0, .3), rnd.uniform(1.0, 1.7) * (1 if not tall else .8))
        for i in range(3): rock(x + rnd.uniform(-3.6, 3.6) * (1 if not tall else .7), Y - rnd.uniform(2.6, 3.4) * (1 if not tall else .8), rnd.uniform(.25, .5), i + k * 7)
    # Messages on their way from one house to the other, in an arc.
    N = 9
    for i in range(N):
        t = (i + .5) / N; x = -X + 2 * X * t; z = 2.9 + math.sin(math.pi * t) * (3.6 if not tall else 3.3)
        lantern(x, Y - .6, z, (.52 if i % 2 else .74) * (1 if not tall else .72), (WARM, ROSE, VIOLET, BLUE, TEAL)[min(4, i * 5 // N)], 2.6, 1 if i % 2 else -1, .1 - .2 * (i % 2), .0)
    light('AREA', (-10, 2, 16), 1500, (1, .72, .62), 12, (0, 17, 1)); light('AREA', (12, 0, 18), 1200, (.7, .55, 1), 12, (0, 17, 1))
    look((0, -3.5, 2.9), (0, 17, 1.1 if not tall else -1.6), 32 if not tall else 34)
if which == 'private':
    moon(30 if not tall else 14, 170, 29 if not tall else 44, 6, (.82, 1, .93), 2.4)
    range_(150, 28, (.018, .090, .088), 31); range_(105, 16, (.009, .048, .052), 35); range_(76, 8, (.004, .023, .029), 39)
    Y = 15
    island(0, Y, 3.6, 1.0, 9, (.026, .095, .065)); house(0, Y - .5, .82, 1.35, (.56, .43, .33), (.05, .20, .19), .16)
    for a, r, s in ((.5, 2.3, 1.5), (1.1, 2.4, 1.9), (1.75, 2.3, 1.6), (2.35, 2.5, 1.8), (2.9, 2.2, 1.2), (.12, 2.5, 1.1)): pine(r * math.cos(a), Y + .5 + r * .55 * math.sin(a), .35, s)
    for i, (x, y) in enumerate(((-2.9, -2.4), (2.5, -2.5), (3.4, -1.6), (-1.6, -2.9))): rock(x, Y + y, .3 + .08 * i, i + 50)
    # Nothing gets through this bubble.
    bpy.ops.mesh.primitive_uv_sphere_add(radius=4.35, location=(0, Y, .55), segments=128, ring_count=64); g = smooth(bpy.context.object)
    m = bpy.data.materials.new('shield'); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    o1 = nt.nodes.new('ShaderNodeOutputMaterial'); mix = nt.nodes.new('ShaderNodeMixShader'); tr = nt.nodes.new('ShaderNodeBsdfTransparent'); ads = nt.nodes.new('ShaderNodeAddShader')
    em = nt.nodes.new('ShaderNodeEmission'); em.inputs[0].default_value = (.12, .95, .74, 1); em.inputs[1].default_value = 1.5
    gl = nt.nodes.new('ShaderNodeBsdfGlossy'); gl.inputs['Roughness'].default_value = .03
    lw = nt.nodes.new('ShaderNodeLayerWeight'); lw.inputs[0].default_value = .5; po = nt.nodes.new('ShaderNodeMath'); po.operation = 'POWER'; po.inputs[1].default_value = 4.5
    nt.links.new(lw.outputs['Facing'], po.inputs[0]); mm = nt.nodes.new('ShaderNodeMath'); mm.operation = 'MULTIPLY_ADD'; mm.inputs[1].default_value = .85; mm.inputs[2].default_value = .025; nt.links.new(po.outputs[0], mm.inputs[0])
    nt.links.new(em.outputs[0], ads.inputs[0]); nt.links.new(gl.outputs[0], ads.inputs[1])
    nt.links.new(mm.outputs[0], mix.inputs[0]); nt.links.new(tr.outputs[0], mix.inputs[1]); nt.links.new(ads.outputs[0], mix.inputs[2]); nt.links.new(mix.outputs[0], o1.inputs[0]); add(g, m)
    # Fireflies inside.
    fm = mat('fly', (1, .8, .3), emit=(1, .75, .3), power=18)
    for i in range(34):
        a, r = rnd.uniform(0, 6.3), rnd.uniform(.8, 3.6); z = rnd.uniform(1.0, 3.6)
        if r * r + z * z > 14: continue
        bpy.ops.mesh.primitive_uv_sphere_add(radius=rnd.uniform(.015, .035), location=(r * math.cos(a), Y + r * .7 * math.sin(a) - .8, z), segments=8, ring_count=6); add(bpy.context.object, fm)
    light('AREA', (9, 0, 18), 900, (.45, 1, .85), 12, (0, Y, 1)); light('AREA', (-9, 2, 9), 500, (.6, .9, 1), 8, (0, Y, 1))
    look((0, -4.2 if not tall else -8, 2.6), (0, Y, -.3 if not tall else -2.6), 31 if not tall else 36)
bpy.ops.render.render(write_still=True)
