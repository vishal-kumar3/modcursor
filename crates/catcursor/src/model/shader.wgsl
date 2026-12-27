struct VIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

struct VOut {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
};

@group(0) @binding(0) var albedo: texture_2d<f32>;
@group(0) @binding(1) var albedo_sampler: sampler;

@vertex
fn vs(input: VIn) -> VOut {
    var output: VOut;
    output.position = vec4<f32>(input.position, 1.0);
    output.normal = input.normal;
    output.uv = input.uv;
    return output;
}

@fragment
fn fs(input: VOut) -> @location(0) vec4<f32> {
    let light = normalize(vec3<f32>(0.35, 0.6, 0.72));
    let diffuse = 0.55 + 0.55 * max(dot(normalize(input.normal), light), 0.0);
    return vec4<f32>(textureSample(albedo, albedo_sampler, input.uv).rgb * diffuse, 1.0);
}
