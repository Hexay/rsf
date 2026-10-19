// rsf-game ocean: displaced camera-centred grid and its surface shading (our code; maths from
// the Nature/Water/Ocean disassembly, see rust_ocean_bindings.wesl). At water.reflections 0 the
// mainland ocean colour has alpha 1, so vanilla's refracted water body never shows: the surface is
// lit colour + sky reflection + foam, faded towards the unrefracted scene behind it over the first
// metres of water (here plain alpha blending; depth from the terrain height map, not the scene).

import bevy_pbr::render::{
    mesh_functions,
    mesh_view_bindings as vb,
    forward_io::{Vertex, decompress_vertex},
    view_transformations::position_world_to_clip,
    pbr_types,
    pbr_functions::main_pass_post_lighting_processing,
};
import rsf_game::rust_ocean_bindings::{
    ou, displacement, height_map, clamp_sampler, unity_xz, terrain_uv, shore_at, octave_weights,
    wave_sample, shore_wave, shore_displacement, shore_wave_foam,
};
import rsf_game::rust_ocean_shade::{surface_normal, foam_texture, foam_layers, environment};

struct OceanVertexOutput {
    @builtin(position) position: vec4<f32>,
    // displaced world position (Bevy)
    @location(0) world: vec3<f32>,
    // undisplaced Unity xz: where the wave textures are looked up
    @location(1) rest: vec2<f32>,
}

@vertex
fn vertex(v: Vertex) -> OceanVertexOutput {
    let vtx = decompress_vertex(v, v.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let p = mesh_functions::mesh_position_local_to_world(world_from_local, vec4(vtx.position, 1.0)).xyz;
    let u = unity_xz(p);
    let s = shore_at(u);
    let w = octave_weights(s, distance(p, vb::view.world_position.xyz), true);
    let offshore = select(0.0, 1.0, s.dist > 0.0);
    let d = wave_sample(displacement, u, w).xyz * offshore + shore_displacement(shore_wave(u, s), s.dir);
    let world = p + vec3(d.x, d.y, -d.z);
    var out: OceanVertexOutput;
    out.position = position_world_to_clip(world);
    out.world = world;
    out.rest = u;
    return out;
}

// Unity's FresnelLerp between the specular colour and the grazing term.
fn fresnel(spec: vec3<f32>, grazing: f32, n_dot_v: f32) -> vec3<f32> {
    let t = pow(1.0 - n_dot_v, 5.0);
    return mix(spec, vec3(grazing), t);
}

@fragment
fn fragment(in: OceanVertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let cam = vb::view.world_position.xyz;
    let cam_dist = distance(in.world, cam);
    let v = normalize(cam - in.world);
    let u = unity_xz(in.world);
    let s = shore_at(u);
    let w = octave_weights(s, cam_dist, false);
    let nu = surface_normal(in.rest, w);
    let n = vec3(nu.x, nu.y, -nu.z);

    var sun_dir = vec3(0.0, 1.0, 0.0);
    var sun = vec3(0.0);
    if vb::lights.n_directional_lights > 0u {
        sun_dir = vb::lights.directional_lights[0].direction_to_light;
        sun = vb::lights.directional_lights[0].color.rgb;
    }

    // Water depth under the surface and the view path through it.
    // Heights are per terrain vertex: vertex i sits at uv i / (res - 1), texel i's centre at
    // (i + 0.5) / res.
    let dim = vec2<f32>(textureDimensions(height_map));
    let huv = (terrain_uv(u) * (dim - 1.0) + 0.5) / dim;
    let ground = textureSampleLevel(height_map, clamp_sampler, huv, 0.0).r;
    let depth = max(in.world.y - ground, 0.0);
    let path = depth / max(abs(v.y), 0.02);
    let fade = min(pow(saturate(path * (ou.fade.x + 1.0)), ou.fade.y), 1.0);

    let smooth_ = ou.spec.a;
    let pr = 1.0 - smooth_;
    let reflectivity = max(max(ou.spec.r, ou.spec.g), ou.spec.b);
    let albedo = ou.color.rgb * (1.0 - reflectivity);
    let n_dot_v = abs(dot(n, v));
    let n_dot_l = saturate(dot(n, sun_dir));
    let r = reflect(-v, n);
    let env = environment(vec3(r.x, max(r.y, 0.0), r.z), pr * (1.7 - 0.7 * pr));
    // Vanilla's ambient is flat SH; here the environment's irradiance plus Bevy's ambient light.
    let ambient = env.irradiance + vb::lights.ambient_color.rgb;

    // Disney-style diffuse with vanilla's retro-reflection term, sun + ambient from above.
    let l_dot_h = saturate(dot(sun_dir, normalize(sun_dir + v)));
    let fd90 = pr * (1.0 + l_dot_h) - 0.5;
    let scatter = (1.0 + fd90 * pow(1.0 - n_dot_l, 5.0)) * (1.0 + fd90 * pow(1.0 - n_dot_v, 5.0));
    let diffuse = sun * (scatter * n_dot_l * 0.307335) + ambient;
    let roughness = pr * pr;
    let grazing = saturate(smooth_ + reflectivity);
    var color = albedo * diffuse
        + env.radiance * fresnel(ou.spec.rgb, grazing, n_dot_v) / (roughness * roughness + 1.0);

    // Foam: wave folds in deep water, breaking shore waves, and the waterline edge.
    let fold = wave_sample(displacement, in.rest, vec2(1.0, 0.25)).a;
    let deep = saturate(s.dist / ou.atten.x) * saturate(abs(s.depth) / ou.atten.y);
    let crest = clamp((ou.foam.x - fold) * ou.foam.y, 0.0, 2.0) * deep + shore_wave_foam(shore_wave(u, s));
    let dist_fade = 1.0 - saturate(cam_dist / ou.atten.z);
    let edge = (1.0 - saturate(path / ou.fade.z)) * ou.detail.w;
    let mask = saturate((edge + crest) * dist_fade);
    let foam = foam_layers(mask, foam_texture(in.rest));
    color = mix(color, foam.rgb * (ambient * 2.5 + sun), foam.a);

    var alpha = fade;
    if !front {
        // Seen from below: the dimly lit water body (underwater rendering is not ported).
        color = albedo * ambient * 0.5;
        alpha = 1.0;
    }
    var pbr_input = pbr_types::pbr_input_new();
    pbr_input.world_position = vec4(in.world, 1.0);
    pbr_input.frag_coord = in.position;
    pbr_input.material.flags |= pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    let lit = main_pass_post_lighting_processing(pbr_input, vec4(color * vb::view.exposure, 1.0));
    return vec4(lit.rgb * alpha, alpha);
}
