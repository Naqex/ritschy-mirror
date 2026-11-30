// Naqex Mirror. Based on RitschyMirror, Copyright (c) 2026 RitschyRigz, MIT.
Texture2D Src : register(t0);
SamplerState Smp : register(s0);
cbuffer Params : register(b0) {
    float SourceScale;
    float SourcePeak;
    uint SourceLinear;
    uint ToneMap;
};
struct VertexOut { float4 position : SV_Position; float2 uv : TEXCOORD0; };
VertexOut VSMain(uint id : SV_VertexID) {
    VertexOut result;
    float2 uv = float2((id << 1) & 2, id & 2);
    result.uv = uv;
    result.position = float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return result;
}
float3 ToLinear(float3 x) {
    return x <= 0.04045 ? x / 12.92 : pow((x + 0.055) / 1.055, 2.4);
}
float3 ToSrgb(float3 x) {
    x = saturate(x);
    return x <= 0.0031308 ? x * 12.92 : 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}
float4 PSMain(VertexOut input) : SV_Target {
    float3 value = Src.Sample(Smp, input.uv).rgb;
    // FP16 capture is linear scRGB even for an SDR monitor. Decode BGRA only.
    if (!SourceLinear) value = ToLinear(saturate(value));
    value *= SourceScale;
    if (ToneMap && SourcePeak > 1.0001) {
        // Extended Reinhard on luminance; deliberately not labelled BT.2390.
        float luma = max(dot(value, float3(0.2126, 0.7152, 0.0722)), 0);
        float mapped = luma * (1 + luma / (SourcePeak * SourcePeak)) / (1 + luma);
        value *= luma > 0 ? mapped / luma : 0;
        // Compress out-of-gamut excursions toward mapped neutral before clipping.
        float3 neutral = mapped.xxx;
        float3 delta = value - neutral;
        float scale = 1;
        [unroll] for (uint channel = 0; channel < 3; ++channel) {
            if (delta[channel] > 0) scale = min(scale, (1 - mapped) / delta[channel]);
            if (delta[channel] < 0) scale = min(scale, -mapped / delta[channel]);
        }
        value = neutral + delta * saturate(scale);
    }
    return float4(ToSrgb(value), 1);
}
