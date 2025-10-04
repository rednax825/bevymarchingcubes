@group(0) @binding(0) var<storage, read_write> image: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<u32>(textureDimensions(image));
    if (gid.x >= dims.x || gid.y >= dims.y) { return; }

    // Simple horizontal + vertical gradient
    let color = vec4<f32>(f32(gid.x) / f32(dims.x), f32(gid.y) / f32(dims.y), 0.0, 1.0);
    textureStore(image, vec2<i32>(gid.xy), color);
}

