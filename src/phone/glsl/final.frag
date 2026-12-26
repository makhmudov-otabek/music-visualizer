#version 300 es

precision highp float;
precision highp int;

struct Music {
    vec2 size;
    float time;
    float passed;
    float pulse;
    float since_beat;
    float loudness;
    float calm;
    vec4 colors[3];
    vec4 background;
    vec4 bars[32];
    vec4 waves[64];
    float travel;
    float cover;
    float caption;
    float unused;
};
uniform highp sampler2D _group_0_binding_1_fs;

layout(std140) uniform Music_block_0Fragment { Music _group_0_binding_0_fs; };

uniform highp sampler2D _group_1_binding_1_fs;

layout(location = 0) out vec4 _fs2p_location0;

vec4 written(vec2 at) {
    bool local = false;
    if (!(any(lessThan(at, vec2(0.0))))) {
        local = any(greaterThanEqual(at, vec2(uvec2(textureSize(_group_1_binding_1_fs, 0).xy))));
    } else {
        local = true;
    }
    bool _e14 = local;
    if (_e14) {
        return vec4(0.0);
    }
    vec4 _e20 = texelFetch(_group_1_binding_1_fs, ivec2(uvec2(at)), 0);
    return _e20;
}

vec4 on_screen(vec4 pixel_1) {
    vec3 hue = vec3(0.0);
    vec3 color = vec3(0.0);
    vec2 _e6 = _group_0_binding_0_fs.size;
    vec4 seen = textureLod(_group_0_binding_1_fs, vec2((pixel_1.xy / _e6)), 0.0);
    vec3 light = seen.xyz;
    float strongest = max(max(light.x, light.y), light.z);
    float cover_1 = (1.0 - exp((-1.6 * strongest)));
    vec4 _e23 = _group_0_binding_0_fs.background;
    vec3 background = _e23.xyz;
    float dark = (1.0 - smoothstep(0.1, 0.5, dot(background, vec3(0.33))));
    hue = (light / vec3(max(strongest, 0.0001)));
    vec3 _e38 = hue;
    hue = mix(_e38, vec3(1.0), ((0.65 * dark) * pow(cover_1, 6.0)));
    vec3 _e47 = hue;
    color = mix(background, _e47, cover_1);
    vec3 _e50 = color;
    color = mix(_e50, seen.xyz, (1.0 - clamp(seen.w, 0.0, 1.0)));
    vec2 size = vec2(uvec2(textureSize(_group_1_binding_1_fs, 0).xy));
    float _e65 = _group_0_binding_0_fs.size.x;
    float _e69 = _group_0_binding_0_fs.size.y;
    float short_ = min(_e65, _e69);
    float _e74 = _group_0_binding_0_fs.size.x;
    float _e82 = _group_0_binding_0_fs.size.y;
    vec2 corner = floor(vec2(((_e74 - size.x) / 2.0), ((_e82 - size.y) - (0.03 * short_))));
    vec2 at_1 = (pixel_1.xy - corner);
    vec4 _e95 = written((at_1 - vec2(1.5)));
    vec4 _e100 = written((at_1 + vec2(1.5)));
    vec4 _e106 = written((at_1 + vec2(-1.5, 1.5)));
    float shadow = max(_e95.w, max(_e100.w, _e106.w));
    vec3 _e110 = color;
    float _e115 = _group_0_binding_0_fs.caption;
    color = mix(_e110, background, ((0.7 * shadow) * _e115));
    vec4 _e118 = written(at_1);
    vec3 ink = mix(vec3(0.02), _e118.xyz, dark);
    vec3 _e123 = color;
    float _e129 = _group_0_binding_0_fs.caption;
    color = mix(_e123, ink, ((0.9 * _e118.w) * _e129));
    float noise = (fract((52.982918 * fract(dot(pixel_1.xy, vec2(0.06711056, 0.00583715))))) - 0.5);
    vec3 _e143 = color;
    vec3 _e146 = color;
    return vec4(max((_e143 + ((noise / 400.0) * sqrt((_e146 + vec3(0.002))))), vec3(0.0)), 1.0);
}

float bar(float place) {
    float at_2 = clamp(((place * 128.0) - 0.5), 0.0, 126.999);
    uint i_1 = uint(at_2);
    uint next = (i_1 + 1u);
    float start = _group_0_binding_0_fs.bars[(i_1 / 4u)][(i_1 - 4u * (i_1 / 4u))];
    float to = _group_0_binding_0_fs.bars[(next / 4u)][(next - 4u * (next / 4u))];
    return mix(start, to, smoothstep(0.0, 1.0, fract(at_2)));
}

float wave(float place_1) {
    float at_3 = (clamp(place_1, 0.0, 1.0) * 254.999);
    uint i_2 = uint(at_3);
    uint next_1 = (i_2 + 1u);
    float start_1 = _group_0_binding_0_fs.waves[(i_2 / 4u)][(i_2 - 4u * (i_2 / 4u))];
    float to_1 = _group_0_binding_0_fs.waves[(next_1 / 4u)][(next_1 - 4u * (next_1 / 4u))];
    return mix(start_1, to_1, fract(at_3));
}

float note_at(float place_2) {
    return (abs((place_2 - 0.5)) * 2.0);
}

vec3 note_light(float note) {
    float _e3 = _group_0_binding_0_fs.pulse;
    float at_4 = (clamp((note + (0.3 * _e3)), 0.0, 1.0) * 2.0);
    vec4 _e15 = _group_0_binding_0_fs.colors[0];
    vec4 _e20 = _group_0_binding_0_fs.colors[1];
    vec3 low = mix(_e15.xyz, _e20.xyz, min(at_4, 1.0));
    vec4 _e28 = _group_0_binding_0_fs.colors[2];
    return mix(low, _e28.xyz, max((at_4 - 1.0), 0.0));
}

float fade(float left) {
    float _e3 = _group_0_binding_0_fs.passed;
    return pow(left, _e3);
}

void main() {
    vec4 pixel = gl_FragCoord;
    float _e5 = _group_0_binding_0_fs.size.y;
    vec4 _e10 = on_screen(vec4(pixel.x, (_e5 - pixel.y), pixel.zw));
    vec3 light_1 = _e10.xyz;
    vec3 bright = ((1.055 * pow(light_1, vec3(0.41666666))) - vec3(0.055));
    _fs2p_location0 = vec4(mix(bright, (light_1 * 12.92), lessThanEqual(light_1, vec3(0.0031308))), 1.0);
    return;
}

