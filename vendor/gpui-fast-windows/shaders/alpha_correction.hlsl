// Nakroth DirectX 11/12 ClearType / Grayscale Alpha Correction HLSL Shader
// Adapted from MuaraAI/FluxCode gpui-fast-windows architecture

cbuffer AlphaParams : register(b0) {
    float4 foreground_color;
    float gamma;
    float enhanced_contrast;
    float2 inv_atlas_size;
};

Texture2D<float4> glyph_atlas : register(t0);
SamplerState point_sampler : register(s0);

struct PSInput {
    float4 position : SV_POSITION;
    float2 uv       : TEXCOORD0;
};

float gamma_correct_channel(float alpha, float luma) {
    float g = max(gamma, 1.0);
    float boosted = saturate(alpha + enhanced_contrast * alpha * (1.0 - alpha) * (1.0 - luma));
    return pow(boosted, 1.0 / g);
}

float4 PSMain(PSInput input) : SV_TARGET {
    float4 sample_alpha = glyph_atlas.Sample(point_sampler, input.uv);
    float luma = dot(foreground_color.rgb, float3(0.2126, 0.7152, 0.0722));
    float corrected = gamma_correct_channel(sample_alpha.r, luma);
    float final_alpha = corrected * foreground_color.a;
    return float4(foreground_color.rgb * final_alpha, final_alpha);
}
