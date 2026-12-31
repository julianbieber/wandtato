import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import wandtato::gameplay::light::{light_at, light_count, lights, reveal, scatter, swirl};

const STEEPEST: f32 = 2.0;
const TILE: f32 = 896.0;
const PATCH: f32 = 660.0;
const CHOICES: f32 = 9.0;
const LIGHT_HEIGHT: f32 = 0.1;
const LIGHT_GAIN: f32 = 1.7;
const MOON: vec3<f32> = vec3(-0.55, 0.6, 0.58);
const MOONLIGHT: vec3<f32> = vec3(0.07, 0.085, 0.12);

@group(constants::MATERIAL_BIND_GROUP) @binding(1) var slopes: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var slopes_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var colors: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var colors_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var rim_slopes: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var rim_slopes_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var rim_colors: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var rim_colors_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var<uniform> patches_from: vec4<f32>;

struct Part {
    uv: vec2<f32>,
    turned: bool,
    flip: vec2<f32>,
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let at = in.world_position.xy;
    let choice = swirl(at / PATCH + patches_from.xy) * CHOICES;
    let blend = smoothstep(0.35, 0.65, fract(choice));
    let here = part_of_tile(at, i32(choice));
    let next = part_of_tile(at, i32(choice) + 1);

    let tile_slope = mix(
        slope_of(here, textureSample(slopes, slopes_sampler, here.uv).rg),
        slope_of(next, textureSample(slopes, slopes_sampler, next.uv).rg),
        blend,
    );
    let rim_slope = textureSample(rim_slopes, rim_slopes_sampler, in.uv).rg;
    let slope = tile_slope + (rim_slope * 2.0 - 1.0) * STEEPEST;

    let tile_color = mix(
        textureSample(colors, colors_sampler, here.uv).rgb,
        textureSample(colors, colors_sampler, next.uv).rgb,
        blend,
    );
    let rim_color = textureSample(rim_colors, rim_colors_sampler, in.uv);
    let color = rim_color.rgb + tile_color * (1.0 - rim_color.a);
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

fn part_of_tile(at: vec2<f32>, choice: i32) -> Part {
    let flip = select(vec2(-1.0), vec2(1.0), vec2((choice & 1) == 0, (choice & 2) == 0));
    let turned = (choice & 4) != 0;
    let there = select(at, at.yx, turned) * flip;
    let shift = vec2(scatter(vec2(choice, 3)), scatter(vec2(choice, 5)));
    return Part(vec2(there.x, -there.y) / TILE + shift, turned, flip);
}

fn slope_of(part: Part, sampled: vec2<f32>) -> vec2<f32> {
    let slope = (sampled * 2.0 - 1.0) * STEEPEST * part.flip;
    return select(slope, slope.yx, part.turned);
}
