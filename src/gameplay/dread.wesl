import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_sprite_render::mesh2d::view_bindings::view;
import wandtato::gameplay::light::{light_at, light_count, lights, reveal};

const REACH: f32 = 0.24;
const ROUNDING: f32 = 0.2;
const SHADE: f32 = 0.85;
const BLOOD: vec3<f32> = vec3(0.085, 0.002, 0.003);

@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> strength: vec4<f32>;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let nearness = nearness_to_edge(in.position.xy);
    let cover = SHADE * strength.x * smoothstep(0.0, 1.0, nearness);
    if cover <= 0.0 {
        return vec4(0.0);
    }
    var light = vec3(0.0);
    for (var i = 0u; i < light_count(); i++) {
        light += light_at(lights.sources[i], in.world_position.xy);
    }
    let red = BLOOD * strength.x * pow(nearness, 8.0);
    return vec4(red / reveal(light), cover);
}

fn nearness_to_edge(pixel: vec2<f32>) -> f32 {
    let size = view.viewport.zw;
    let shorter = min(size.x, size.y);
    let half_size = 0.5 * size / shorter;
    let at = abs((pixel - view.viewport.xy) / shorter - half_size);
    let beyond = at - half_size + ROUNDING;
    let outside = length(max(beyond, vec2(0.0))) + min(max(beyond.x, beyond.y), 0.0) - ROUNDING;
    return saturate(1.0 + outside / REACH);
}
