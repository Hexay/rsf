"""C# objects the state dump reads by IL2CPP reflection (agent/objects.js), one row per type.

find: 'scene' = active scene components (Object.FindObjectsOfType), 'asset' = every loaded
object incl. assets (Resources.FindObjectsOfTypeAll). Up to `max` instances (default 4) are
written as "Type", "Type#1", ... Nested parameter objects (TOD_CycleParameters, Climate's
WeatherParameters, ...) come in through their owner's fields, to `depth` (default 2); the cloud
and weather configs nest deeper (VolumeCloudsConfig -> WeatherLayer -> NoiseLayer -> fields).
Camera, QualitySettings and Screen come from Unity getters (agent/unity_state.js).
"""
OBJECTS = [
    # (C# type, namespace, find, depth)
    ('TOD_Sky', '', 'scene', 3),
    ('TOD_Time', '', 'scene', 2),
    ('TOD_Components', '', 'scene', 2),
    ('TOD_Scattering', '', 'scene', 2),
    ('TOD_Camera', '', 'scene', 2),
    ('TOD_WeatherManager', '', 'scene', 2),
    ('Climate', '', 'scene', 5),
    ('VolumeClouds', '', 'scene', 5),
    ('WaterSystem', '', 'scene', 3),
    ('OceanSettings', '', 'asset', 3),
    ('TerrainConfig', '', 'asset', 2),
    ('TerrainTexturing', '', 'scene', 2),
]


def rows():
    return [{'type': t, 'ns': ns, 'find': find, 'depth': depth} for t, ns, find, depth in OBJECTS]
