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

float wave(float place) {
    float at = (clamp(place, 0.0, 1.0) * 254.999);
    uint i_1 = uint(at);
    uint next = (i_1 + 1u);
    float start = _group_0_binding_0_fs.waves[(i_1 / 4u)][(i_1 - 4u * (i_1 / 4u))];
    float to = _group_0_binding_0_fs.waves[(next / 4u)][(next - 4u * (next / 4u))];
    return mix(start, to, fract(at));
}

float bar(float place_1) {
    float at_1 = clamp(((place_1 * 128.0) - 0.5), 0.0, 126.999);
    uint i_2 = uint(at_1);
    uint next_1 = (i_2 + 1u);
    float start_1 = _group_0_binding_0_fs.bars[(i_2 / 4u)][(i_2 - 4u * (i_2 / 4u))];
    float to_1 = _group_0_binding_0_fs.bars[(next_1 / 4u)][(next_1 - 4u * (next_1 / 4u))];
    return mix(start_1, to_1, smoothstep(0.0, 1.0, fract(at_1)));
}

vec3 note_light(float note) {
    float _e3 = _group_0_binding_0_fs.pulse;
    float at_2 = (clamp((note + (0.3 * _e3)), 0.0, 1.0) * 2.0);
    vec4 _e15 = _group_0_binding_0_fs.colors[0];
    vec4 _e20 = _group_0_binding_0_fs.colors[1];
    vec3 low = mix(_e15.xyz, _e20.xyz, min(at_2, 1.0));
    vec4 _e28 = _group_0_binding_0_fs.colors[2];
    return mix(low, _e28.xyz, max((at_2 - 1.0), 0.0));
}

float note_at(float place_2) {
    return (abs((place_2 - 0.5)) * 2.0);
}

float fade(float left) {
    float _e3 = _group_0_binding_0_fs.passed;
    return pow(left, _e3);
}

void main() {
    vec4 pixel = gl_FragCoord;
    float _e5 = _group_0_binding_0_fs.size.x;
    float place_3 = (pixel.x / _e5);
    float _e13 = _group_0_binding_0_fs.size.y;
    float up = (1.0 - ((2.0 * pixel.y) / _e13));
    float _e20 = _group_0_binding_0_fs.size.y;
    float one_pixel = (2.0 / _e20);
    float _e26 = _group_0_binding_0_fs.size.x;
    float _e30 = _group_0_binding_0_fs.size.y;
    float shape = (_e26 / _e30);
    float _e34 = _group_0_binding_0_fs.calm;
    float speed = (1.0 - (0.7 * _e34));
    float _e39 = wave(place_3);
    float line = (0.42 * _e39);
    float _e44 = wave((place_3 + 0.00390625));
    float _e46 = wave((place_3 - 0.00390625));
    float slope = ((0.42 * (_e44 - _e46)) / ((4.0 * 0.00390625) * shape));
    float away = (abs((up - line)) / sqrt((1.0 + (slope * slope))));
    float _e61 = bar(place_3);
    float _e62 = note_at(place_3);
    vec3 _e63 = note_light(_e62);
    float _e70 = _group_0_binding_0_fs.pulse;
    vec3 line_light = ((_e63 * ((0.006 + (0.012 * _e61)) + (0.003 * _e70))) / vec3(((away + (2.0 * one_pixel)) + 0.004)));
    float side = sign(up);
    float flow = ((side * (0.18 + (0.7 * _e61))) * speed);
    float _e93 = _group_0_binding_0_fs.time;
    float _e108 = _group_0_binding_0_fs.time;
    float sway = ((0.05 * sin((((up * 5.0) + ((_e93 * 0.7) * speed)) + (4.0 * place_3)))) + (0.03 * sin((((up * 11.0) - ((_e108 * 1.1) * speed)) + (9.0 * place_3)))));
    float _e122 = _group_0_binding_0_fs.passed;
    float from_up = (up - (flow * _e122));
    float _e128 = _group_0_binding_0_fs.passed;
    float from_place = (place_3 - ((sway * speed) * _e128));
    vec2 start_2 = vec2(from_place, ((1.0 - from_up) / 2.0));
    vec4 old = textureLod(_group_0_binding_1_fs, vec2(start_2), 0.0);
    float _e147 = _group_0_binding_0_fs.time;
    float folds = (0.75 + (0.25 * sin((((place_3 * 70.0) * shape) + (3.0 * sin(((up * 2.0) + ((_e147 * 0.4) * speed))))))));
    float _e172 = fade(mix(0.03, 0.22, (folds * (0.4 + (0.6 * _e61)))));
    vec3 trail = ((old.xyz * old.w) * _e172);
    vec3 glow = min(line_light, vec3(3.0));
    _fs2p_location0 = vec4(max(glow, trail), 1.0);
    return;
}

