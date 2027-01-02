import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import wandtato::gameplay::light::{light_at, light_count, lights, reveal};

const STEEPEST: f32 = 2.0;
const LIGHT_HEIGHT: f32 = 0.1;
const LIGHT_GAIN: f32 = 1.7;
const MOON: vec3<f32> = vec3(-0.55, 0.6, 0.58);
const MOONLIGHT: vec3<f32> = vec3(0.07, 0.085, 0.12);
const SCATTERED: f32 = 0.2;

@group(constants::MATERIAL_BIND_GROUP) @binding(1) var colors: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var colors_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var slopes: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var slopes_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let at = in.world_position.xy;
    let color = textureSample(colors, colors_sampler, in.uv);
    let drawn = (textureSample(slopes, slopes_sampler, in.uv).rg * 2.0 - 1.0) * STEEPEST;
    let up = normalize(vec3(-turned(drawn, turn_of(in)), 1.0));

    var light = vec3(0.0);
    var caught = MOONLIGHT * max(dot(up, MOON), 0.0);
    for (var i = 0u; i < light_count(); i++) {
        let source = lights.sources[i];
        let arriving = light_at(source, at);
        let to_light = normalize(vec3(source.at.xy - at, source.at.z * LIGHT_HEIGHT + 1.0));
        light += arriving;
        caught += arriving * mix(max(dot(up, to_light), 0.0), 1.0, SCATTERED) * LIGHT_GAIN;
    }
    return vec4(color.rgb * caught / reveal(light), color.a);
}

fn turned(slope: vec2<f32>, turn: vec2<f32>) -> vec2<f32> {
    return vec2(slope.x * turn.x - slope.y * turn.y, slope.x * turn.y + slope.y * turn.x);
}

@if(VERTEX_COLORS)
fn turn_of(in: VertexOutput) -> vec2<f32> {
    return in.color.xy;
}

@else
fn turn_of(in: VertexOutput) -> vec2<f32> {
    return vec2(1.0, 0.0);
}
