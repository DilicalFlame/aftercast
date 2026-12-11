# A studio product shot, rendered by `aftercast motion blender <this folder>`.
# Plain bpy, with `ac` (the aftercast blender kit) for the studio, lights and camera.
# Every move is a keyframe on a frame number: the same frames come out on every render.

ac.stage(seconds=5, fps=25, size=(1920, 1080))
ac.studio(color=(0.93, 0.93, 0.94))
ac.lights(key=300)

# The subject: a model beside this file (ac.model("product.glb", size=1.6)), or a stand-in.
import bpy

bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0, 0.7), scale=(0.9, 0.9, 1.4))
thing = bpy.context.active_object
bpy.ops.object.transform_apply(scale=True)
bpy.ops.object.modifier_add(type="BEVEL")
thing.modifiers["Bevel"].width, thing.modifiers["Bevel"].segments = 0.12, 6
bpy.ops.object.shade_smooth()
ac.material(thing, (0.85, 0.25, 0.2), rough=0.25)
ac.turntable(thing, turns=0.25)

# A slow push in: the camera eases from wide to close.
cam = ac.camera((0, -9, 2.2), target=(0, 0, 0.7), lens=55, fstop=2.0)
ac.key(cam, "location", 1, (0, -9, 2.2))
ac.key(cam, "location", 125, (0.8, -6.5, 1.6))
