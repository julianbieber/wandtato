import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

const MAX_LIGHTS: u32 = 128u;

const NIGHT_REVEAL: f32 = 0.11;
const NIGHT_HAZE: vec3<f32> = vec3(0.0004, 0.0005, 0.0012);
const FULL_REVEAL: f32 = 0.9;
const HAZE: f32 = 0.03;
const CORE: f32 = 5.0;
const GRAIN: f32 = 0.12;

struct Source {
    at: vec4<f32>,
    color: vec4<f32>,
}

struct Lights {
    count: vec4<u32>,
    sources: array<Source, MAX_LIGHTS>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> lights: Lights;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    var light = vec3(0.0);
    for (var i = 0u; i < light_count(); i++) {
        light += light_at(lights.sources[i], in.world_position.xy);
    }
    let grain = 1.0 + GRAIN * (noise(floor(in.position.xy)) - 0.5);
    return vec4((NIGHT_HAZE + light * HAZE) * grain, reveal(light));
}

fn light_count() -> u32 {
    return min(lights.count.x, MAX_LIGHTS);
}

fn light_at(source: Source, at: vec2<f32>) -> vec3<f32> {
    let distance = distance(at, source.at.xy) / max(source.at.z, 0.001);
    let square = distance * distance;
    let fade = saturate(1.0 - square);
    return source.color.rgb * fade * fade / (1.0 + CORE * square);
}

fn reveal(light: vec3<f32>) -> f32 {
    let brightness = max(light.r, max(light.g, light.b));
    return min(NIGHT_REVEAL + brightness, FULL_REVEAL);
}

fn noise(at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(at, vec2(0.06711056, 0.00583715))));
}
