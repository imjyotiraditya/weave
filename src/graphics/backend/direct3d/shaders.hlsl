cbuffer Window : register(b0)
{
    // From logical pixels to the two units across the target.
    float2 scale;
};

cbuffer Source : register(b1)
{
    // From the positions in vertices to a share of the texture.
    float2 uv_scale;
    bool is_mask;
};

Texture2D source : register(t0);
SamplerState stretched : register(s0);

struct Corner
{
    float4 position : SV_Position;
    float2 uv : TEXCOORD;
    float4 color : COLOR;
};

Corner place(float2 position : POSITION, int2 uv : TEXCOORD, float4 color : COLOR)
{
    Corner corner;
    corner.position = float4(position * scale + float2(-1.0, 1.0), 0.0, 1.0);
    corner.uv = uv * uv_scale;
    corner.color = color;
    return corner;
}

// Colours are blended as sRGB values, which is what text is drawn for. A little
// noise, less than one step of 8-bit colour, hides bands in gradients, which are
// left of their texture.
float4 fill(Corner corner) : SV_Target
{
    float4 texel = source.Sample(stretched, corner.uv);
    float4 color = corner.color * (is_mask ? texel.rrrr : texel);
    if (corner.uv.x < 0.0)
    {
        float noise = frac(dot(corner.position.xy, float2(0.06711056, 0.00583715)));
        noise = (frac(52.9829189 * noise) - 0.5) * 0.95;
        color.rgb += noise / 255.0;
    }
    return color;
}
