use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::{
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_graph::{self, RenderGraph, RenderLabel},
        render_resource::{
            binding_types::texture_storage_2d,
            *,
        },
        renderer::{RenderContext, RenderDevice},
        texture::GpuImage,
        Render, RenderApp, RenderStartup, RenderSystems,
    }, shader::PipelineCacheError,
};
use std::borrow::Cow;

// Constants used in this file
const SHADER_ASSET_PATH: &str = "shaders/minimal.wgsl";
const DISPLAY_FACTOR: u32 = 1;
const WORKGROUP_SIZE: u32 = 8;
const SIZE: (u32, u32) = (720, 720);


// Plugin entry point
pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        // Add the main-world startup system that runs the setup function
        app.add_systems(Startup, setup);

        // Add ExtractResourcePlugin to copy the RenderPipelineResource into the render world
        app.add_plugins(ExtractResourcePlugin::<SimpleComputeImage>::default());

        // Access the render sub-app
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .add_systems(RenderStartup, init_simple_compute_pipeline)
                .add_systems(
                    Render,
                    prepare_bind_group
                        .in_set(RenderSystems::PrepareBindGroups)
                        .run_if(not(resource_exists::<SimpleComputeBindGroup>)),
                );

            let mut render_graph = render_app.world_mut().resource_mut::<RenderGraph>();
            render_graph.add_node(SimpleComputeNodeLabel, SimpleComputeNode::default());
            render_graph.add_node_edge(SimpleComputeNodeLabel, bevy::render::graph::CameraDriverLabel);
        }
    }
}

// A resouce to store the image handle
#[derive(Resource, Clone, ExtractResource)]
pub struct SimpleComputeImage {
    pub texture_1: Handle<Image>,
}

// A label to identify our custom render node in the render graph
#[derive(Debug, Hash, PartialEq, Eq, Clone, RenderLabel)]
struct SimpleComputeNodeLabel;

enum SimpleComputeState {
    Loading,
    Update,
}

// A simple render graph node
struct SimpleComputeNode {
    state: SimpleComputeState,
}

impl Default for SimpleComputeNode {
    fn default() -> Self {
        Self {
            state: SimpleComputeState::Loading,
        }
    }
}

// A resource to hold the pipeline (bind group layout and cached pipeline Ids)
#[derive(Resource)]
struct SimpleComputePipeline {
    texture_bind_group_layout: BindGroupLayout,
    pipeline: CachedComputePipelineId,
}

#[derive(Resource)]
struct SimpleComputeBindGroup(BindGroup);


// Sets up the texture, the sprite and camera
fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    // set up the compute shader target image
    let mut image = Image::new_target_texture(SIZE.0, SIZE.1, TextureFormat::Rgba32Float);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.texture_descriptor.usage =
        TextureUsages::COPY_DST
        | TextureUsages::STORAGE_BINDING
        | TextureUsages::TEXTURE_BINDING;
    let image_handle = images.add(image);

    // spawn sprite and camera (include transforms)
    commands.spawn((
        Sprite {
            image: image_handle.clone(),
            custom_size: Some(Vec2::new(SIZE.0 as f32, SIZE.1 as f32)),
            ..default()
        },
        Transform::from_scale(Vec3::splat(DISPLAY_FACTOR as f32)),
        GlobalTransform::default(),
    ));
    commands.spawn((Camera2d, Transform::default(), GlobalTransform::default()));

    // insert the image as a resource for rendering
    commands.insert_resource(SimpleComputeImage { texture_1: image_handle });
}

// runs each frame, sets up bind group with the texture
fn prepare_bind_group(
    mut commands: Commands,
    pipeline_opt: Option<Res<SimpleComputePipeline>>,
    existing_bind: Option<Res<SimpleComputeBindGroup>>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    simple_compute_image: Res<SimpleComputeImage>,
    render_device: Res<RenderDevice>,
) {
    // If a bind group already exists, nothing to do.
    if existing_bind.is_some() {
        return;
    }

    // Pipeline must exist (queued) before we attempt to create a bind group.
    let pipeline = match pipeline_opt {
        Some(p) => p,
        None => return,
    };

    // Ensure the GPU-side image is ready (uploaded)
    let view = match gpu_images.get(&simple_compute_image.texture_1) {
        Some(v) => v,
        None => return,
    };

    // Create bind group once
    let bind_group = render_device.create_bind_group(
        None,
        &pipeline.texture_bind_group_layout,
        &BindGroupEntries::sequential((&view.texture_view,)),
    );

    commands.insert_resource(SimpleComputeBindGroup(bind_group));
    info!("SimpleComputeBindGroup created");
}

// sets the bind group layout and queues the compute pipeline
fn init_simple_compute_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    pipeline_cache: Res<PipelineCache>,
) {
    // sets up the bind group layout to hold just the texture
    let texture_bind_group_layout = render_device.create_bind_group_layout(
        "SimpleComputeShaderImage",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly),
            ),
        ),
    );
    let shader = asset_server.load(SHADER_ASSET_PATH);

    // Queue compute pipeline; compilation happens asynchronously.
    let pipeline = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        layout: vec![texture_bind_group_layout.clone()],
        shader: shader.clone(),
        entry_point: Some(Cow::from("update")),
        ..default()
    });

    commands.insert_resource(SimpleComputePipeline {
        texture_bind_group_layout,
        pipeline,
    });
}

impl render_graph::Node for SimpleComputeNode {
    fn update(&mut self, world: &mut World) {
        // Use non-panicking lookups; if resources aren't present, stay in Loading.
        let pipeline_res = world.get_resource::<SimpleComputePipeline>();
        let pipeline_cache_res = world.get_resource::<PipelineCache>();

        let (pipeline, pipeline_cache) = match (pipeline_res, pipeline_cache_res) {
            (Some(p), Some(pc)) => (p, pc),
            _ => return,
        };

        // Check pipeline compilation state and transition when ready.
        match pipeline_cache.get_compute_pipeline_state(pipeline.pipeline) {
            bevy::render::render_resource::CachedPipelineState::Ok(_) => {
                if let SimpleComputeState::Loading = self.state {
                    info!("SimpleComputeNode: pipeline ready -> Update");
                    self.state = SimpleComputeState::Update;
                }
            }
            bevy::render::render_resource::CachedPipelineState::Err(PipelineCacheError::ShaderNotLoaded(_)) => {
                // still loading; remain in Loading
            }
            bevy::render::render_resource::CachedPipelineState::Err(err) => {
                // fatal compile error — log (or panic if you want to fail fast)
                error!("SimpleComputeNode: pipeline error while compiling shader: {:?}", err);
            }
            _ => {
                // Not queued/pending — remain Loading
            }
        }
    }

    fn run(
        &self,
        _graph: &mut render_graph::RenderGraphContext,
        render_context: &mut RenderContext,
        world: &World,
    ) -> Result<(), render_graph::NodeRunError> {
        // Only run when state is Update
        if let SimpleComputeState::Update = self.state {
            // Safely get bind group, pipeline resource and pipeline cache
            let bind_group = match world.get_resource::<SimpleComputeBindGroup>() {
                Some(bg) => &bg.0,
                None => return Ok(()), // no bind group yet
            };
            let pipeline = match world.get_resource::<SimpleComputePipeline>() {
                Some(p) => p,
                None => return Ok(()),
            };
            let pipeline_cache = match world.get_resource::<PipelineCache>() {
                Some(pc) => pc,
                None => return Ok(()),
            };

            // Double-check pipeline state is Ok before grabbing compiled pipeline
            use bevy::render::render_resource::CachedPipelineState;
            match pipeline_cache.get_compute_pipeline_state(pipeline.pipeline) {
                CachedPipelineState::Ok(_) => {}
                _ => return Ok(()),
            }

            // Get compiled pipeline, if ready — otherwise skip
            if let Some(compiled) = pipeline_cache.get_compute_pipeline(pipeline.pipeline) {
                let mut pass = render_context
                    .command_encoder()
                    .begin_compute_pass(&ComputePassDescriptor::default());

                pass.set_bind_group(0, bind_group, &[]);
                pass.set_pipeline(compiled);
                pass.dispatch_workgroups(SIZE.0 / WORKGROUP_SIZE, SIZE.1 / WORKGROUP_SIZE, 1);
            }
        }

        Ok(())
    }
}

