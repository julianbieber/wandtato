import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import wandtato::gameplay::light::{light_at, light_count, lights, reveal};

const LIGHT_HEIGHT: f32 = 0.1;
const LIGHT_GAIN: f32 = 1.7;
const MOST_CAUGHT: f32 = 2.2;
const SCATTERED_IN_THE_AIR: f32 = 0.45;
const SCATTERED_AT_REST: f32 = 0.25;
const MOON: vec3<f32> = vec3(-0.55, 0.6, 0.58);
const MOONLIGHT: vec3<f32> = vec3(0.07, 0.085, 0.12);

const HEIGHTS: u32 = 8u;
const SHADES: u32 = 32u;
const STEEPNESS: f32 = 0.45;
const SHADOW: f32 = 0.45;

struct Look {
    corner: vec4<f32>,
    colors: array<vec4<f32>, 16>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(1) var grains: texture_2d<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> look: Look;

@if(VERTEX_COLORS)
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4(lit(vec4(in.color.rgb, 0.0), vec3(0.0, 0.0, 1.0), SCATTERED_IN_THE_AIR, in.world_position.xy), in.color.a);
}

@else
@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let at = in.world_position.xy;
    let cell = vec2<i32>(floor(at / look.corner.z) - look.corner.xy);
    let grain = textureLoad(grains, cell, 0).rg;
    if grain.g % HEIGHTS == 0u {
        let is_shaded = height(cell + vec2(-1, 1)) > 0.0;
        return vec4(0.0, 0.0, 0.0, select(0.0, SHADOW, is_shaded));
    }
    let east = height(cell + vec2(1, 0)) - height(cell - vec2(1, 0));
    let north = height(cell + vec2(0, 1)) - height(cell - vec2(0, 1));
    let up = normalize(vec3(-vec2(east, north) * STEEPNESS, 1.0));
    let shade = 0.75 + 0.5 * f32(grain.g / HEIGHTS) / f32(SHADES);
    let color = look.colors[grain.r] * vec4(vec3(shade), 1.0);
    return vec4(lit(color, up, SCATTERED_AT_REST, at), 1.0);
}

fn height(cell: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(grains));
    return f32(textureLoad(grains, clamp(cell, vec2(0), size - 1), 0).g % HEIGHTS);
}

fn lit(color: vec4<f32>, up: vec3<f32>, scattered: f32, at: vec2<f32>) -> vec3<f32> {
    var light = vec3(0.0);
    var caught = MOONLIGHT * max(dot(up, MOON), 0.0);
    for (var i = 0u; i < light_count(); i++) {
        let source = lights.sources[i];
        let arriving = light_at(source, at);
        let to_light = normalize(vec3(source.at.xy - at, source.at.z * LIGHT_HEIGHT + 1.0));
        light += arriving;
        caught += arriving * mix(max(dot(up, to_light), 0.0), 1.0, scattered) * LIGHT_GAIN;
    }
    let brightest = max(caught.r, max(caught.g, caught.b));
    let white = vec3(brightest);
    return color.rgb * mix(caught, white, color.a) / (1.0 + brightest / MOST_CAUGHT) / reveal(light);
}
