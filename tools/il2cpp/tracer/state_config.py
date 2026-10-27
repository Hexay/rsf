"""C# objects the state dump reads by IL2CPP reflection (agent/objects.js), one row per type.

find: 'scene' = active scene components (Object.FindObjectsOfType), 'asset' = every loaded
object incl. assets (Resources.FindObjectsOfTypeAll). Up to `max` instances (default 4) are
written as "Type", "Type#1", ... Nested parameter objects (TOD_CycleParameters, Climate's
WeatherParameters, ...) come in through their owner's fields, to depth 2.
Camera, QualitySettings and Screen come from Unity getters (agent/unity_state.js).
"""
OBJECTS = [
    # (C# type, namespace, find)
    ('TOD_Sky', '', 'scene'),
    ('TOD_Time', '', 'scene'),
    ('TOD_Components', '', 'scene'),
    ('TOD_Scattering', '', 'scene'),
    ('TOD_Camera', '', 'scene'),
    ('TOD_WeatherManager', '', 'scene'),
    ('Climate', '', 'scene'),
    ('VolumeClouds', '', 'scene'),
    ('WaterSystem', '', 'scene'),
    ('OceanSettings', '', 'asset'),
    ('TerrainConfig', '', 'asset'),
    ('TerrainTexturing', '', 'scene'),
]


def rows():
    return [{'type': t, 'ns': ns, 'find': find} for t, ns, find in OBJECTS]
