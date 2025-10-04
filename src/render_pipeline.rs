use bevy::prelude::*;

pub struct RenderPipelinePlugin;

impl Plugin for RenderPipelinePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, hello_world);
    }
}

fn hello_world() {
    println!("hello!");
}
