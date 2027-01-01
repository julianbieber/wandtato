import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import wandtato::gameplay::light::{arrives, lights};

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4(0.0, 0.0, 0.0, 1.0 - arrives(lights.sight, in.world_position.xy));
}
