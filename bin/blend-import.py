"""Shared by the native and Node .blend exporters inside Blender."""

import json
import math

import bpy


def action_curves(action):
    if not hasattr(action, "layers"):  # Blender before layered actions
        yield from action.fcurves
        return
    for layer in action.layers:
        for strip in layer.strips:
            for bag in strip.channelbags:
                yield from bag.fcurves


def restore_frames(scene, origins, scale):
    # glTF time zero is local to each clip. The importer starts the keys at
    # zero even when scene.frame_start is nonzero.
    for action in bpy.data.actions:
        offset = origins.get(action.name, scene.frame_start)
        if offset == 0 and scale == 1:
            continue
        for curve in action_curves(action):
            for key in curve.keyframe_points:
                key.co.x = key.co.x * scale + offset
                key.handle_left.x = key.handle_left.x * scale + offset
                key.handle_right.x = key.handle_right.x * scale + offset
            curve.update()

    # The importer also stashes actions in muted NLA tracks. Keep their source
    # and playback intervals aligned with the restored keys.
    for obj in scene.objects:
        if not obj.animation_data:
            continue
        for track in obj.animation_data.nla_tracks:
            for strip in track.strips:
                start, end = strip.action.frame_range
                if end > start:
                    strip.action_frame_end = end
                    strip.action_frame_start = start
                    strip.frame_start = start
                    strip.frame_end = end


def import_sculta_glb(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    with open(path, "rb") as glb:
        header = glb.read(20)
        doc = json.loads(glb.read(int.from_bytes(header[12:16], "little")))
    extras = doc["asset"].get("extras")
    timeline = extras.get("sculta_timeline") if isinstance(extras, dict) else None
    if not timeline:
        bpy.ops.import_scene.gltf(filepath=path)
        return

    scene = bpy.context.scene
    start, end = timeline["frame_start"], timeline["frame_end"]
    fps = timeline["fps"]
    if not (0 <= start < end and start == int(start) and end == int(end)):
        raise ValueError("Blender requires non-negative integer playback frames")
    scene.frame_end = int(end)
    scene.frame_start = int(start)
    if (scene.frame_start, scene.frame_end) != (start, end):
        raise ValueError("Playback range exceeds Blender's frame limits")
    # Import at an integer rate. Apply fractional FPS after import so the
    # key spacing does not depend on how the importer interprets fps_base.
    scene.render.fps = max(1, round(fps))
    scene.render.fps_base = 1
    bpy.ops.import_scene.gltf(filepath=path)
    origins = {a["name"]: a["extras"]["sculta_origin_frame"] for a in doc.get("animations", [])}
    restore_frames(scene, origins, fps / scene.render.fps)
    scene.render.fps_base = scene.render.fps / fps
    if not math.isclose(scene.render.fps / scene.render.fps_base, fps, rel_tol=1e-6):
        raise ValueError("Frame rate exceeds Blender's supported range")
    scene.frame_set(scene.frame_start)
