// Nakroth DirectX 11/12 Color Text & Subpixel Glyph Rasterizer HLSL Shader
// Preserves crisp 12px-13.5px JetBrains Mono & emoji/SVG glyphs on #121216

cbuffer TextRasterParams : register(b0) {
    float4 text_color;
    float4 background_hint;
    float subpixel_weight;
    float dpi_scale;
    float2 padding;
};

Texture2D<float4> color_atlas : register(t0);
SamplerState linear_sampler : register(s0);

struct PSInput {
    float4 position : SV_POSITION;
    float2 uv       : TEXCOORD0;
};

float4 PSMain(PSInput input) : SV_TARGET {
    float4 texel = color_atlas.Sample(linear_sampler, input.uv);
    // Color emoji / SVG sprite fast path (premultiplied RGBA)
    if (texel.a > 0.0 && any(texel.rgb != texel.rrr)) {
        return texel;
    }
    // Monochrome subpixel glyph path with crisp edge sharpening
    float coverage = saturate(texel.r * (1.0 + 0.12 * subpixel_weight));
    float3 rgb = lerp(background_hint.rgb, text_color.rgb, coverage);
    return float4(rgb * coverage, coverage * text_color.a);
}
