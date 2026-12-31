import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import wandtato::gameplay::light::{light_at, light_count, lights, reveal};

const STEEPEST: f32 = 2.0;
const LIGHT_HEIGHT: f32 = 0.1;
const LIGHT_GAIN: f32 = 1.7;
const MOON: vec3<f32> = vec3(-0.55, 0.6, 0.58);
const MOONLIGHT: vec3<f32> = vec3(0.07, 0.085, 0.12);

@group(constants::MATERIAL_BIND_GROUP) @binding(1) var slopes: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var slopes_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var colors: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var colors_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let at = in.world_position.xy;
    let slope = (textureSample(slopes, slopes_sampler, in.uv).rg * 2.0 - 1.0) * STEEPEST;
    let color = textureSample(colors, colors_sampler, in.uv).rgb;
    let up = normalize(vec3(-slope, 1.0));

    var light = vec3(0.0);
    var caught = MOONLIGHT * max(dot(up, MOON), 0.0);
    for (var i = 0u; i < light_count(); i++) {
        let source = lights.sources[i];
        let arriving = light_at(source, at);
        let to_light = normalize(vec3(source.at.xy - at, source.at.z * LIGHT_HEIGHT + 1.0));
        light += arriving;
        caught += arriving * max(dot(up, to_light), 0.0) * LIGHT_GAIN;
    }
    return vec4(color * caught / reveal(light), 1.0);
}
