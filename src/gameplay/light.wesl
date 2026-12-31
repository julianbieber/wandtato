import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

const MAX_LIGHTS: u32 = 128u;

const NIGHT_REVEAL: f32 = 0.11;
const NIGHT_HAZE: vec3<f32> = vec3(0.0004, 0.0005, 0.0012);
const FULL_REVEAL: f32 = 0.9;
const HAZE: f32 = 0.03;
const THINNEST_FOG: f32 = 0.35;
const THICKEST_FOG: f32 = 3.2;
const FOG_PALENESS: f32 = 0.2;
const CORE: f32 = 5.0;
const GRAIN: f32 = 0.12;

struct Source {
    at: vec4<f32>,
    color: vec4<f32>,
}

struct Lights {
    count: vec4<u32>,
    seconds: vec4<f32>,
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
    let glow = mix(light, vec3(max(light.r, max(light.g, light.b))), FOG_PALENESS);
    let haze = NIGHT_HAZE + glow * HAZE * fog(in.world_position.xy);
    return vec4(haze * grain, reveal(light));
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

fn fog(at: vec2<f32>) -> f32 {
    let seconds = lights.seconds.x;
    let banks = swirl(at / 150.0 + seconds * vec2(0.17, 0.05));
    let wisps = swirl(at * vec2(0.013, 0.021) + seconds * vec2(-0.1, 0.14) + 2.0 * banks);
    return mix(THINNEST_FOG, THICKEST_FOG, smoothstep(0.25, 0.8, 0.5 * (banks + wisps)));
}

fn swirl(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let inside = at - cell;
    let ease = inside * inside * (3.0 - 2.0 * inside);
    let corner = vec2<i32>(cell);
    let low = mix(scatter(corner), scatter(corner + vec2(1, 0)), ease.x);
    let high = mix(scatter(corner + vec2(0, 1)), scatter(corner + vec2(1, 1)), ease.x);
    return mix(low, high, ease.y);
}

fn scatter(cell: vec2<i32>) -> f32 {
    var bits = (bitcast<u32>(cell.x) * 0x9e3779b9u) ^ (bitcast<u32>(cell.y) * 0x85ebca6bu);
    bits = (bits ^ (bits >> 15u)) * 0x2c1b3c6du;
    bits = (bits ^ (bits >> 12u)) * 0x297a2d39u;
    return f32((bits ^ (bits >> 15u)) & 0xffffu) / 65535.0;
}

fn noise(at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(at, vec2(0.06711056, 0.00583715))));
}
