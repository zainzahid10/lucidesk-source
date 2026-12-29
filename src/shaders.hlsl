// Everything the graphics card draws. Positions are screen pixels; z > 0 lies behind the
// screen and z < 0 comes out of it. At z = 0 a picture is exactly itself.
cbuffer B : register(b0) {
    float4 pos;   // centre x, y, z, turn around the upright axis
    float4 size;  // width, height, turn around the level axis, opacity
    float4 look;  // glow, cut corner, blur, dim
    float4 view;  // screen width, height, vanishing point
    float4 more;  // depends on the shader
    float4 from;  // where shards come from: x, y; time; extra
    float4 c1, c2, c3;
};
Texture2D tex : register(t0);
SamplerState smp : register(s0);
static const float D = 1400;

struct V { float4 p : SV_Position; float2 uv : TEXCOORD0; float4 k : TEXCOORD1; };

float4 project(float3 q) {
    float w = max(1 + q.z / D, 0.05);
    float2 v = view.zw;
    float2 c = v / view.xy * float2(2, -2) + float2(-1, 1);
    return float4((q.xy - v) / view.xy * float2(2, -2) + c * w, 0.5 * w, w);
}
float3 heat(float t) { t = saturate(t) * 2; return t < 1 ? lerp(c1.rgb, c2.rgb, t) : lerp(c2.rgb, c3.rgb, t - 1); }
float hash(float2 p) { p = frac(p * float2(123.34, 456.21)); p += dot(p, p + 45.32); return frac(p.x * p.y); }
float noise(float2 p) {
    float2 i = floor(p), f = frac(p); f = f * f * (3 - 2 * f);
    return lerp(lerp(hash(i), hash(i + float2(1, 0)), f.x), lerp(hash(i + float2(0, 1)), hash(i + 1), f.x), f.y);
}
float2 corner(uint id) { return float2(id == 1 || id == 2 || id == 4, id == 2 || id == 4 || id == 5); }
float cutBox(float2 p, float2 b, float cut) {
    float d = max(abs(p.x) - b.x, abs(p.y) - b.y);
    return max(d, (abs(p.x + p.y) - (b.x + b.y - cut)) * 0.7071);
}

// ---- a card in space
V vsCard(uint id : SV_VertexID) {
    float room = 40;
    float2 uv = (corner(id) * (size.xy + 2 * room) - room) / size.xy;
    float2 l = (uv - 0.5) * size.xy;
    float3 q = float3(l.x * cos(pos.w), l.y * cos(size.z), l.x * sin(pos.w) + l.y * sin(size.z));
    V o; o.p = project(q + pos.xyz); o.uv = uv; o.k = 0; return o;
}
float4 psCard(V i) : SV_Target {
    float2 p = (i.uv - 0.5) * size.xy;
    float d = cutBox(p, size.xy * 0.5, look.y);
    float aa = max(fwidth(d), 0.001);
    float inside = look.y < 0.5 && look.x <= 0 ? step(d, 0) : saturate(0.5 - d / aa);
    float4 c = 0;
    if (look.z > 0) {
        float2 o = exp2(look.z) * 0.7 / size.xy;
        [unroll] for (int a = -1; a <= 1; a++) [unroll] for (int b = -1; b <= 1; b++) c += tex.SampleLevel(smp, i.uv + float2(a, b) * o, look.z) / 9;
    } else c = tex.Sample(smp, i.uv);
    // A glass plate behind see-through pictures
    float3 plate = lerp(float3(0.045, 0.03, 0.085), heat(i.uv.x) * 0.35, 0.18 + 0.35 * look.x * (1 - i.uv.y));
    float back = more.x * (1 - c.a);
    c = float4(c.rgb + plate * back, c.a + back);
    c.rgb *= 1 - look.w;
    c *= inside;
    float along = saturate((i.uv.x + i.uv.y) * 0.5);
    float edge = more.y * saturate(1.4 - abs(d + 0.8) / max(aa, 1));
    c.rgb = c.rgb * (1 - edge) + heat(along) * edge; c.a = max(c.a, edge);
    float g = look.x * exp(-max(d, 0) / 11) * (1 - inside) * 0.55;
    c += float4(heat(along) * g, g * 0.35);
    return c * size.w;
}

// ---- the space behind the desktop
V vsFull(uint id : SV_VertexID) { V o; o.uv = corner(id); o.p = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1); o.k = 0; return o; }
float4 psSpace(V i) : SV_Target {
    float2 p = (i.uv - view.zw / view.xy) * float2(view.x / view.y, 1);
    float t = from.z * 0.06;
    float n = noise(p * 1.6 + float2(t, -t * 0.7));
    float m = noise(p * 2.7 + n * 1.8 + float2(-t * 1.3, t));
    float band = exp(-pow((p.y + 0.12 + (m - 0.5) * 0.75 + p.x * 0.12) * 2.6, 2));
    float3 c = float3(0.018, 0.010, 0.040) + heat(saturate(n * 0.9 + p.x * 0.35 + 0.05)) * band * m * 0.42;
    c += heat(m) * pow(saturate(1 - length(p * float2(0.55, 1) - float2(0, 0.72))), 3) * 0.25;
    [unroll] for (int k = 1; k <= 2; k++) {
        float2 g = p * (26 * k) + float2(t * 2 * k, t * k), cell = floor(g);
        float h = hash(cell + k * 17);
        float s = saturate(1 - length(frac(g) - 0.3 - 0.4 * float2(h, hash(cell + 3))) * (9 + 14 * h));
        c += s * s * step(0.72, h) * (0.5 + 0.5 * sin(from.z * (1 + 3 * h) + h * 40)) * lerp(1, heat(h), 0.5);
    }
    c += (hash(i.p.xy * 0.013) - 0.5) / 160; // no visible steps in the dark
    return float4(max(c, 0), 1) * size.w;
}

// ---- a window that assembles from shards, or falls apart
V vsShard(uint id : SV_VertexID, uint n : SV_InstanceID) {
    float2 grid = more.xy, cell = float2(n % (uint)grid.x, n / (uint)grid.x), uv0 = (cell + 0.5) / grid;
    float2 home = pos.xy + (uv0 - 0.5) * size.xy;
    float h = hash(cell + 7.7), h2 = hash(cell * 1.7 + 3.1), h3 = hash(cell + 91.3);
    float away = length(home - from.xy) / length(size.xy + abs(pos.xy - from.xy));
    float t = more.z * 1.75 - (away * 0.55 + h * 0.2);
    float k = saturate(t); k = 1 - pow(1 - k, 4);
    float air = sin(3.14159 * k);
    float2 path = home - from.xy, side = normalize(float2(-path.y, path.x) + 0.001);
    float3 q = float3(lerp(from.xy, home, k) + side * air * (h - 0.35) * 260, air * -(120 + 520 * h2));
    float2 l = (corner(id) - 0.5) * size.xy / grid * lerp(0.35, 1, k);
    float a = (1 - k) * (h - 0.5) * 9, b = (1 - k) * (h3 - 0.5) * 11;
    l = float2(l.x * cos(a) - l.y * sin(a), l.x * sin(a) + l.y * cos(a));
    q += float3(l.x * cos(b), l.y, l.x * sin(b));
    V o; o.p = project(q); o.uv = (cell + corner(id)) / grid;
    o.k = float4(1 - k, saturate(t * 8 + 0.0), corner(id));
    return o;
}
float4 psShard(V i) : SV_Target {
    float4 c = tex.SampleLevel(smp, i.uv, 0);
    float e = i.k.x;
    float2 w = abs(i.k.zw - 0.5) * 2;
    float rim = smoothstep(0.72, 1, max(w.x, w.y));
    float lit = saturate(e * 2.2);
    c.rgb = lerp(c.rgb, c.rgb * 0.5 + heat(saturate(i.uv.x * 0.7 + e * 0.6)) * (0.25 + rim) * c.a, lit);
    // light runs over the finished window once
    float sweep = exp(-pow((i.uv.x + i.uv.y * 0.35 - (more.z - 0.62) * 4.6) * 7, 2)) * (1 - lit) * smoothstep(0.55, 0.7, more.z) * (1 - smoothstep(0.9, 1, more.z));
    c.rgb += heat(i.uv.x) * sweep * 0.55 * c.a;
    return c * i.k.y * size.w;
}

// ---- a window that turns to dust
V vsDust(uint id : SV_VertexID, uint n : SV_InstanceID) {
    float2 grid = more.xy, cell = float2(n % (uint)grid.x, n / (uint)grid.x), uv0 = (cell + 0.5) / grid;
    float2 home = pos.xy + (uv0 - 0.5) * size.xy;
    float h = hash(cell + 7.7), h2 = hash(cell * 1.3 + 3.1);
    float t = saturate(more.z * 1.9 - (uv0.x * 0.55 + noise(uv0 * 5) * 0.28 + h * 0.07));
    float2 wind = float2(210 + 420 * h, -130 - 330 * h2) * t * t;
    wind += (float2(noise(uv0 * 6 + t * 1.6), noise(uv0 * 6 + 9 - t * 1.4)) - 0.5) * 360 * t;
    float2 l = (corner(id) - 0.5) * size.xy / grid * (1 - t * 0.72);
    V o; o.p = project(float3(home + wind + l, -t * 380 * h));
    o.uv = (cell + corner(id)) / grid; o.k = float4(t, 1 - smoothstep(0.35, 1, t), corner(id)); return o;
}
float4 psDust(V i) : SV_Target {
    float4 c = tex.SampleLevel(smp, i.uv, 0);
    float burn = smoothstep(0, 0.12, i.k.x);
    c.rgb = lerp(c.rgb, c.rgb * 0.35 + heat(i.k.x * 1.3) * c.a, burn);
    float dot = lerp(1, saturate(1.6 - length(i.k.zw - 0.5) * 3), burn);
    return c * i.k.y * dot;
}

// ---- a wave of light around a window that has just opened
float4 psPulse(V i) : SV_Target {
    float2 p = i.uv * view.xy - pos.xy;
    float d = cutBox(p, size.xy * 0.5, 10);
    float r = more.z * more.x;
    float ring = exp(-abs(d - r) / (3 + r * 0.16)) * step(-1, d);
    float g = ring * pow(1 - more.z, 1.6);
    float a = frac(atan2(p.y, p.x) / 6.2832 + 0.5);
    return float4(heat(abs(a * 2 - 1)) * g, g * 0.3);
}

// ---- the wallpaper: a dark world under a sky of light. from.xy is the middle of the main
// screen, from.w its height, from.z the time; more.xy is where the pointer pulls.
float4 psWorld(V i) : SV_Target {
    float2 p = (i.uv * view.xy - from.xy) / from.w;
    float t = from.z * 0.05;
    float2 s = p + more.xy * 0.012;
    float n = noise(s * 1.5 + float2(t, -t * 0.6));
    float m = noise(s * 2.6 + n * 1.9 + float2(-t * 1.2, t));
    float band = exp(-pow((s.y + 0.16 + (m - 0.5) * 0.7 - s.x * 0.22) * 2.5, 2));
    float3 c = float3(0.012, 0.009, 0.030) + heat(saturate(n * 0.8 + s.x * 0.30 + 0.15)) * band * m * 0.40;
    [unroll] for (int k = 1; k <= 2; k++) {
        float2 g = (p + more.xy * 0.006 * k) * (24 * k) + 7 * k, cell = floor(g);
        float h = hash(cell + k * 17);
        float q = saturate(1 - length(frac(g) - 0.3 - 0.4 * float2(h, hash(cell + 3))) * (9 + 14 * h));
        c += q * q * step(0.74, h) * (0.55 + 0.45 * sin(from.z * (0.6 + 2 * h) + h * 40)) * lerp(1, heat(h), 0.5);
    }
    // The world: its lit rim, the air above it and lines of light on its night side
    float2 o = p - float2(0.36, 1.02) - more.xy * 0.03;
    float r = length(o), R = 0.86, d = r - R;
    float a = atan2(o.x, -o.y);
    float lit = exp(-pow((a + 0.42) * 1.15, 2));
    float3 hue = heat(saturate(0.55 + a * 0.55));
    float px = 1.5 * max(more.z, 1) / from.w; // drawn small, the rim is as soft as its pixels
    float ground = saturate(0.5 - d / px);
    float3 air = hue * (exp(-max(d, 0) * 9) * 0.34 + exp(-max(d, 0) * 46) * 0.75) * lit;
    float z = sqrt(saturate(1 - r * r / (R * R)));
    float2 q2 = o / (R * (0.35 + z)) + float2(from.z * 0.004, 0);
    float2 wire = abs(frac(q2 * 9 + 0.5) - 0.5);
    float lines = smoothstep(0.035, 0, min(wire.x, wire.y)) * noise(q2 * 5) * saturate(z * 2.2);
    float lights = pow(noise(q2 * 34), 9) * smoothstep(0.38, 0.62, noise(q2 * 6 + 3));
    float3 land = float3(0.010, 0.008, 0.022) + hue * lines * 0.11 + lerp(hue, 1, 0.4) * lights * 1.1 * saturate(z * 3);
    land += hue * lit * (pow(1 - z, 5) * 0.85 + pow(1 - z, 18) * 0.9);
    c = lerp(c + air, land, ground);
    c += (hash(i.p.xy * 0.013) - 0.5) / 150;
    return float4(max(c, 0), 1) * size.w;
}
