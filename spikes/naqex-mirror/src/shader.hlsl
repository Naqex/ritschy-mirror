// Naqex Mirror. Based on RitschyMirror, Copyright (c) 2026 RitschyRigz, MIT.
Texture2D Src : register(t0);
SamplerState Smp : register(s0);
cbuffer Params : register(b0) {
    float SourceScale;
    float SourcePeak;
    uint SourceLinear;
    uint ToneMap;
    float Exposure;
    float Saturation;
    float Contrast;
    float Gamma;
    uint Operator;
    float Sharpness;
    float2 Texel;
    float2 CropMin;
    float2 CropMax;
    float4 Shoulder; // knee and compression are computed once on the CPU.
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
float3 HableCurve(float3 x) {
    const float A=.15,B=.50,C=.10,D=.20,E=.02,F=.30;
    return ((x*(A*x+C*B)+D*E)/(x*(A*x+B)+D*F))-E/F;
}
float3 SampleLinear(float2 uv) {
    float3 value=Src.Sample(Smp,clamp(uv,CropMin,CropMax)).rgb;
    return SourceLinear ? max(value,0) : ToLinear(saturate(value));
}
float4 PSMain(VertexOut input) : SV_Target {
    float2 uv=CropMin+input.uv*(CropMax-CropMin);
    float3 value = SampleLinear(uv);
    // FP16 capture is linear scRGB even for an SDR monitor. Decode BGRA only.
    if(Sharpness>0) {
        float3 neighbors=SampleLinear(uv+float2(Texel.x,0))+SampleLinear(uv-float2(Texel.x,0))
            +SampleLinear(uv+float2(0,Texel.y))+SampleLinear(uv-float2(0,Texel.y));
        value=max(value+(value-neighbors*.25)*Sharpness,0);
    }
    value *= SourceScale*exp2(Exposure);
    if (ToneMap && SourcePeak > 1.0001) {
        if(Operator==1) value=value*(1+value/(SourcePeak*SourcePeak))/(1+value);
        else if(Operator==2) value=HableCurve(value)/max(HableCurve(SourcePeak.xxx),1e-6);
        else if(Operator==3) value=saturate((value*(2.51*value+.03))/(value*(2.43*value+.59)+.14));
        else {
        float luma = max(dot(value, float3(0.2126, 0.7152, 0.0722)), 0);
        float mapped;
        if (Operator==4) {
            // Identity below the knee, C1 continuous shoulder, declared peak maps to white.
            float highlights = max(luma - Shoulder.x, 0);
            mapped = min(luma, Shoulder.x) + highlights / (1 + highlights * Shoulder.y);
        } else {
            // Legacy extended Reinhard; deliberately not labelled BT.2390.
            mapped = luma * (1 + luma / (SourcePeak * SourcePeak)) / (1 + luma);
        }
        value *= luma > 0 ? mapped / luma : 0;
        // Compress out-of-gamut excursions toward mapped neutral before clipping.
        float3 neutral = mapped.xxx;
        float3 delta = value - neutral;
        float upper = max(max(delta.r, delta.g), delta.b);
        float lower = min(min(delta.r, delta.g), delta.b);
        float scale = min(1, min((1 - mapped) / max(upper, 1e-6), mapped / max(-lower, 1e-6)));
        value = neutral + delta * saturate(scale);
        }
    }
    float luma=dot(value,float3(.2126,.7152,.0722));
    value=lerp(luma.xxx,value,Saturation);
    value=max((value-.18)*Contrast+.18,0);
    value=pow(value,1/max(Gamma,.001));
    return float4(ToSrgb(value), 1);
}
