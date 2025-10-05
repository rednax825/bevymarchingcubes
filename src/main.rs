use bevy::prelude::*;

use bevymarchingcubes::GamePlugin;

const SIZE: (u32, u32) = (720, 720);

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(
                    WindowPlugin {
                        primary_window: Some(Window {
                            title: "Bevy Marching Cubes".to_string(),
                            resolution: SIZE.into(),
                            ..default()
                        }), 
                        ..default()
                    }
                )
                .set(ImagePlugin::default_nearest()),
        )
        .add_plugins(GamePlugin)
        .run();
}
