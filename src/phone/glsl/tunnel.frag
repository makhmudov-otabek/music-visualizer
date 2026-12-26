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
layout(std140) uniform Music_block_0Fragment { Music _group_0_binding_0_fs; };

uniform highp sampler2D _group_0_binding_1_fs;

layout(location = 0) out vec4 _fs2p_location0;

float bar(float place) {
    float at = clamp(((place * 128.0) - 0.5), 0.0, 126.999);
    uint i_1 = uint(at);
    uint next = (i_1 + 1u);
    float start = _group_0_binding_0_fs.bars[(i_1 / 4u)][(i_1 - 4u * (i_1 / 4u))];
    float to = _group_0_binding_0_fs.bars[(next / 4u)][(next - 4u * (next / 4u))];
    return mix(start, to, smoothstep(0.0, 1.0, fract(at)));
}

vec3 note_light(float note) {
    float _e3 = _group_0_binding_0_fs.pulse;
    float at_1 = (clamp((note + (0.3 * _e3)), 0.0, 1.0) * 2.0);
    vec4 _e15 = _group_0_binding_0_fs.colors[0];
    vec4 _e20 = _group_0_binding_0_fs.colors[1];
    vec3 low = mix(_e15.xyz, _e20.xyz, min(at_1, 1.0));
    vec4 _e28 = _group_0_binding_0_fs.colors[2];
    return mix(low, _e28.xyz, max((at_1 - 1.0), 0.0));
}

float note_at(float place_1) {
    return (abs((place_1 - 0.5)) * 2.0);
}

float line(float away, float width, float one_pixel) {
    float wide = max(width, one_pixel);
    return (((1.0 - smoothstep((0.3 * wide), wide, away)) * width) / wide);
}

float fade(float left) {
    float _e3 = _group_0_binding_0_fs.passed;
    return pow(left, _e3);
}

float wave(float place_2) {
    float at_2 = (clamp(place_2, 0.0, 1.0) * 254.999);
    uint i_2 = uint(at_2);
    uint next_1 = (i_2 + 1u);
    float start_1 = _group_0_binding_0_fs.waves[(i_2 / 4u)][(i_2 - 4u * (i_2 / 4u))];
    float to_1 = _group_0_binding_0_fs.waves[(next_1 / 4u)][(next_1 - 4u * (next_1 / 4u))];
    return mix(start_1, to_1, fract(at_2));
}

void main() {
    vec4 pixel = gl_FragCoord;
    vec3 light = vec3(0.0);
    bool local = false;
    float _e4 = _group_0_binding_0_fs.size.x;
    float _e8 = _group_0_binding_0_fs.size.y;
    float short_ = min(_e4, _e8);
    float _e12 = _group_0_binding_0_fs.calm;
    float calm = (1.0 - (0.7 * _e12));
    vec2 _e22 = _group_0_binding_0_fs.size;
    vec2 screen = (((2.0 * pixel.xy) - _e22) / vec2(short_));
    float _e30 = _group_0_binding_0_fs.time;
    float _e36 = _group_0_binding_0_fs.time;
    vec2 end = ((0.16 * calm) * vec2(sin((_e30 * 0.31)), cos((_e36 * 0.23))));
    vec2 point = (screen - end);
    float far = max(length(point), 0.001);
    float place_3 = fract(((-1.5707964 - atan(point.y, point.x)) / 6.2831855));
    float _e54 = bar(place_3);
    float _e55 = note_at(place_3);
    vec3 _e56 = note_light(_e55);
    float depth = (0.6 / far);
    float one_pixel_1 = (((2.0 / short_) * depth) / far);
    float _e65 = _group_0_binding_0_fs.travel;
    float along = (depth + _e65);
    float air = (exp((-0.38 * depth)) * smoothstep(0.0, 0.5, depth));
    float to_ring = abs((fract(along) - 0.5));
    float _e81 = line((0.5 - to_ring), 0.035, one_pixel_1);
    float to_edge = abs((fract((place_3 * 32.0)) - 0.5));
    float _e96 = line((0.5 - to_edge), 0.05, (32.0 / ((3.1415927 * short_) * far)));
    light = ((_e56 * (0.1 + (1.3 * _e54))) * ((0.9 * _e81) + (0.45 * _e96)));
    vec2 panel = vec2(floor((place_3 * 32.0)), floor(along));
    float chance = fract((sin(dot(panel, vec2(12.9898, 78.233))) * 43758.547));
    float lit = smoothstep((chance - 0.1), (chance + 0.1), ((1.2 * _e54) - 0.05));
    vec3 _e131 = light;
    light = (_e131 + (((_e56 * lit) * _e54) * 0.55));
    float _e139 = _group_0_binding_0_fs.since_beat;
    float way = (_e139 / 0.7);
    if ((way < 1.0)) {
        float _e148 = _group_0_binding_0_fs.calm;
        local = (_e148 < 0.5);
    } else {
        local = false;
    }
    bool _e152 = local;
    if (_e152) {
        float wave_depth = (((5.0 * (1.0 - way)) * (1.0 - way)) + 0.3);
        vec3 _e162 = light;
        light = (_e162 + (((_e56 * 0.35) * (1.0 - way)) * exp((-3.0 * abs((depth - wave_depth))))));
    }
    vec3 _e175 = light;
    light = (_e175 * air);
    vec3 _e177 = light;
    vec3 _e179 = note_light(0.0);
    float _e182 = _group_0_binding_0_fs.loudness;
    light = (_e177 + ((_e179 * (0.002 + (0.012 * _e182))) / vec3(((far * far) + 0.01))));
    float _e196 = _group_0_binding_0_fs.loudness;
    float _e204 = _group_0_binding_0_fs.passed;
    float zoom = (1.0 - (((0.5 + (2.0 * _e196)) * calm) * _e204));
    vec2 _e213 = _group_0_binding_0_fs.size;
    vec2 _e220 = _group_0_binding_0_fs.size;
    vec2 start_2 = ((((((point * zoom) + end) * short_) + _e213) / vec2(2.0)) / _e220);
    vec4 old = textureLod(_group_0_binding_1_fs, vec2(start_2), 0.0);
    float _e230 = fade(0.002);
    vec3 trail = ((old.xyz * old.w) * _e230);
    vec3 _e232 = light;
    _fs2p_location0 = vec4(max(_e232, trail), 1.0);
    return;
}

