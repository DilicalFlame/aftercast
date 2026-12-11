"""aftercast blender kit: run inside Blender by `aftercast motion blender <dir>`.

It runs the folder's scene.py with `ac` (this module's helpers) in hand, then renders on the
GPU: the frames to out/frames, or single frames to out/stills. Blender's own output does
not reach a terminal when it is the Store app, so everything said goes to a log file that
aftercast reads; the last line of the log is JSON.

scene.py builds the shot with plain bpy and these helpers:
    ac.stage(seconds=5, fps=25, size=(1920, 1080))   a clean scene of that length
    ac.studio(color, curve=3)                       a seamless backdrop (a cyclorama)
    ac.lights(key=300, fill=0.35, rim=1.2)          key, fill and rim area lights (watts)
    ac.camera((x, y, z), target=(0, 0, 0), lens=50, focus=None, fstop=2.8)
    ac.model(path)                                  a GLB, FBX, OBJ or STL, on the floor
    ac.text("Name", size=1, depth=0.1)              3D type
    ac.material(obj, color, rough=0.4, metal=0)
    ac.key(obj, "location", frame, value)           a keyframe, eased
    ac.turntable(obj, turns=1)                      one even turn over the shot
    ac.clear_ground()                               a transparent film (render over things)
"""

import json
import math
import os
import runpy
import sys
import traceback

import bpy

ARGS = json.loads(sys.argv[sys.argv.index("--") + 1])
LOG = open(ARGS["log"], "w", encoding="utf-8", buffering=1)
sys.stdout = sys.stderr = LOG


def say(*a):
    print(*a, flush=True)


def gpu():
    """Cycles on the best GPU there is: OptiX, then CUDA, HIP, Metal, oneAPI."""
    prefs = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("OPTIX", "CUDA", "HIP", "METAL", "ONEAPI"):
        try:
            prefs.compute_device_type = kind
            prefs.get_devices()
        except TypeError:
            continue
        devices = [d for d in prefs.devices if d.type == kind]
        if devices:
            for d in prefs.devices:
                d.use = d.type == kind
            bpy.context.scene.cycles.device = "GPU"
            return f"{kind} {devices[0].name}"
    return "CPU"


def stage(seconds=5, fps=25, size=(1920, 1080), engine="CYCLES", samples=128):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = engine
    s.render.resolution_x, s.render.resolution_y = size
    s.render.resolution_percentage = 100
    s.render.fps = fps
    s.frame_start, s.frame_end = 1, max(1, round(seconds * fps))
    s.view_settings.view_transform = "AgX"
    if engine == "CYCLES":
        s.cycles.samples = samples
        s.cycles.use_denoising = True
    world = bpy.data.worlds.new("World")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.15
    s.world = world
    return s


def material(obj, color=(0.8, 0.8, 0.8), rough=0.4, metal=0.0, name=None):
    m = bpy.data.materials.new(name or f"{obj.name} material")
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color[:3], 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    obj.data.materials.clear()
    obj.data.materials.append(m)
    return m


def studio(color=(0.92, 0.92, 0.93), curve=3.0, width=40, depth=20, height=14):
    """A floor that curves up into a wall: no horizon, soft shadows."""
    import bmesh

    prof = [(-depth, 0.0)]
    for i in range(13):  # a quarter circle from the floor up to the wall
        a = i / 12 * math.pi / 2
        prof.append((curve * math.sin(a), curve * (1 - math.cos(a))))
    prof.append((curve, height))
    bm = bmesh.new()
    rows = [[bm.verts.new((x, y + 6, z)) for (y, z) in prof] for x in (-width / 2, width / 2)]
    for j in range(len(prof) - 1):
        bm.faces.new((rows[0][j], rows[1][j], rows[1][j + 1], rows[0][j + 1]))
    mesh = bpy.data.meshes.new("Studio")
    bm.to_mesh(mesh)
    bm.free()
    for p in mesh.polygons:
        p.use_smooth = True
    obj = bpy.data.objects.new("Studio", mesh)
    bpy.context.scene.collection.objects.link(obj)
    material(obj, color, rough=0.9, name="Studio")
    return obj


def _area(name, loc, power, size, color=(1, 1, 1)):
    light = bpy.data.lights.new(name, "AREA")
    light.energy, light.size, light.color = power, size, color
    obj = bpy.data.objects.new(name, light)
    obj.location = loc
    bpy.context.scene.collection.objects.link(obj)
    _aim(obj, (0, 0, 0.8))
    return obj


def _aim(obj, target):
    t = bpy.data.objects.new(f"{obj.name} target", None)
    t.location = target
    bpy.context.scene.collection.objects.link(t)
    c = obj.constraints.new("TRACK_TO")
    c.target, c.track_axis, c.up_axis = t, "TRACK_NEGATIVE_Z", "UP_Y"
    return t


def lights(key=300, fill=0.35, rim=1.2):
    """One soft key from the front left and above, a fill at a third of it, a rim behind."""
    return [
        _area("Key", (-4, -4, 5), key, 3),
        _area("Fill", (5, -3, 2), key * fill, 5),
        _area("Rim", (2, 5, 4), key * rim, 2),
    ]


def camera(loc=(0, -8, 2.5), target=(0, 0, 0.8), lens=50, focus=None, fstop=2.8):
    cam = bpy.data.cameras.new("Camera")
    cam.lens = lens
    obj = bpy.data.objects.new("Camera", cam)
    obj.location = loc
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.scene.camera = obj
    aim = _aim(obj, target)
    if focus is not False:
        cam.dof.use_dof = True
        cam.dof.focus_object = focus or aim
        cam.dof.aperture_fstop = fstop
    return obj


def model(path, size=None):
    """Imported under one empty, standing on the floor at the middle; `size` its height."""
    ext = os.path.splitext(path)[1].lower()
    before = set(bpy.data.objects)
    if ext in (".glb", ".gltf"):
        bpy.ops.import_scene.gltf(filepath=path)
    elif ext == ".fbx":
        bpy.ops.import_scene.fbx(filepath=path)
    elif ext == ".obj":
        bpy.ops.wm.obj_import(filepath=path)
    elif ext == ".stl":
        bpy.ops.wm.stl_import(filepath=path)
    else:
        raise ValueError(f"{path}: a GLB, FBX, OBJ or STL")
    new = [o for o in bpy.data.objects if o not in before]
    root = bpy.data.objects.new(os.path.basename(path), None)
    bpy.context.scene.collection.objects.link(root)
    for o in new:
        if o.parent is None:
            o.parent = root
    bpy.context.view_layer.update()
    pts = [o.matrix_world @ v.co for o in new if o.type == "MESH" for v in o.data.vertices]
    if pts:
        lo = [min(p[i] for p in pts) for i in range(3)]
        hi = [max(p[i] for p in pts) for i in range(3)]
        k = size / max(hi[2] - lo[2], 1e-6) if size else 1
        root.scale = (k, k, k)
        root.location = (-(lo[0] + hi[0]) / 2 * k, -(lo[1] + hi[1]) / 2 * k, -lo[2] * k)
    return root


def text(body, size=1.0, depth=0.1, color=(0.1, 0.1, 0.1), font=None):
    curve = bpy.data.curves.new("Text", "FONT")
    curve.body, curve.size, curve.extrude = body, size, depth
    curve.align_x, curve.align_y = "CENTER", "BOTTOM"
    curve.bevel_depth = depth * 0.15
    if font:
        curve.font = bpy.data.fonts.load(font)
    obj = bpy.data.objects.new("Text", curve)
    obj.rotation_euler = (math.pi / 2, 0, 0)
    bpy.context.scene.collection.objects.link(obj)
    material(obj, color, rough=0.3)
    return obj


def key(obj, path, frame, value):
    setattr(obj, path, value)
    obj.keyframe_insert(path, frame=frame)


def turntable(obj, turns=1):
    s = bpy.context.scene
    key(obj, "rotation_euler", s.frame_start, (0, 0, 0))
    key(obj, "rotation_euler", s.frame_end + 1, (0, 0, turns * 2 * math.pi))
    for fc in _curves(obj):
        for k in fc.keyframe_points:
            k.interpolation = "LINEAR"


def _curves(obj):
    ad = obj.animation_data
    if not ad or not ad.action:
        return []
    if hasattr(ad.action, "fcurves"):
        return list(ad.action.fcurves)
    # Blender 4.4 and later: layered actions
    return [fc for layer in ad.action.layers for strip in layer.strips for bag in strip.channelbags for fc in bag.fcurves]


def clear_ground():
    bpy.context.scene.render.film_transparent = True


def main():
    sys.modules["ac"] = sys.modules[__name__]
    scene_py = os.path.join(ARGS["dir"], "scene.py")
    os.chdir(ARGS["dir"])  # the scene names its files beside it
    say("blender", bpy.app.version_string)
    runpy.run_path(scene_py, init_globals={"ac": sys.modules[__name__], "bpy": bpy}, run_name="__main__")
    s = bpy.context.scene
    if ARGS.get("draft"):  # the moves, quickly: EEVEE (real time) at half size
        s.render.resolution_percentage = 50
        for engine in ("BLENDER_EEVEE_NEXT", "BLENDER_EEVEE"):
            try:
                s.render.engine = engine
                break
            except TypeError:
                continue
        s.eevee.taa_render_samples = 16
    s.render.use_persistent_data = True  # the scene is not built again for every frame
    say("device", gpu() if s.render.engine == "CYCLES" else "EEVEE")
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGBA" if s.render.film_transparent else "RGB"
    out = ARGS["out"]
    total = len(ARGS["stills"]) if ARGS.get("stills") else s.frame_end - s.frame_start + 1
    done = []
    bpy.app.handlers.render_post.append(lambda sc, *_: (done.append(sc.frame_current), say(f"frame {len(done)} of {total}")))
    if ARGS.get("stills"):
        for f in ARGS["stills"]:
            s.frame_set(f)
            s.render.filepath = os.path.join(out, "stills", f"blender {f}.png")
            bpy.ops.render.render(write_still=True)
    else:
        s.render.filepath = os.path.join(out, "frames", "")
        bpy.ops.render.render(animation=True)
    say(json.dumps({
        "fps": s.render.fps / s.render.fps_base, "frames": total, "first": s.frame_start,
        "transparent": s.render.film_transparent,
    }))


try:
    main()
except SystemExit:
    raise
except BaseException:
    traceback.print_exc()
    LOG.flush()
    sys.exit(1)
