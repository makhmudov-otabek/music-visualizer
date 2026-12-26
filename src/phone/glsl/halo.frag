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

uniform highp sampler2D _group_1_binding_0_fs;

layout(location = 0) out vec4 _fs2p_location0;

float note_at(float place) {
    return (abs((place - 0.5)) * 2.0);
}

vec3 note_light(float note) {
    float _e3 = _group_0_binding_0_fs.pulse;
    float at = (clamp((note + (0.3 * _e3)), 0.0, 1.0) * 2.0);
    vec4 _e15 = _group_0_binding_0_fs.colors[0];
    vec4 _e20 = _group_0_binding_0_fs.colors[1];
    vec3 low = mix(_e15.xyz, _e20.xyz, min(at, 1.0));
    vec4 _e28 = _group_0_binding_0_fs.colors[2];
    return mix(low, _e28.xyz, max((at - 1.0), 0.0));
}

float bar(float place_1) {
    float at_1 = clamp(((place_1 * 128.0) - 0.5), 0.0, 126.999);
    uint i_1 = uint(at_1);
    uint next = (i_1 + 1u);
    float start = _group_0_binding_0_fs.bars[(i_1 / 4u)][(i_1 - 4u * (i_1 / 4u))];
    float to = _group_0_binding_0_fs.bars[(next / 4u)][(next - 4u * (next / 4u))];
    return mix(start, to, smoothstep(0.0, 1.0, fract(at_1)));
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
    vec2 _e15 = _group_0_binding_0_fs.size;
    vec2 point = (((2.0 * pixel.xy) - _e15) / vec2(short_));
    float far = length(point);
    float place_3 = fract(((-1.5707964 - atan(point.y, point.x)) / 6.2831855));
    float _e28 = note_at(place_3);
    vec3 _e29 = note_light(_e28);
    float _e32 = _group_0_binding_0_fs.pulse;
    float ring = (0.4 + (0.03 * _e32));
    float _e37 = bar(place_3);
    float edge = (ring + (0.5 * _e37));
    float rays = (0.5 + (0.5 * cos((((place_3 * 2.0) * 3.1415927) * 96.0))));
    float along = clamp(((far - ring) / max((edge - ring), 0.001)), 0.0, 1.0);
    float inside = (smoothstep((ring - 0.005), (ring + 0.005), far) * smoothstep((edge + 0.01), (edge - 0.01), far));
    light = (((_e29 * inside) * (0.12 + (0.5 * pow(rays, (1.0 + (6.0 * along)))))) * (0.3 + _e37));
    float _e88 = bar((place_3 + 0.004));
    float _e91 = bar((place_3 - 0.004));
    float slope = (((_e88 - _e91) * 0.5) / (0.050265484 * max(far, 0.1)));
    float away = (abs((far - edge)) / sqrt((1.0 + (slope * slope))));
    vec3 _e107 = light;
    light = (_e107 + ((_e29 * (0.004 + (0.008 * _e37))) / vec3((away + 0.006))));
    vec3 _e118 = light;
    light = (_e118 + ((_e29 * 0.004) / vec3((abs((far - ring)) + 0.004))));
    float _e130 = _group_0_binding_0_fs.since_beat;
    float way = (_e130 / 0.9);
    if ((way < 1.0)) {
        float _e139 = _group_0_binding_0_fs.calm;
        local = (_e139 < 0.5);
    } else {
        local = false;
    }
    bool _e143 = local;
    if (_e143) {
        float ripple = (ring + (way * 0.9));
        vec3 _e147 = light;
        light = (_e147 + (((_e29 * 0.006) * (1.0 - way)) / vec3((abs((far - ripple)) + 0.008))));
    }
    float _e162 = _group_0_binding_0_fs.loudness;
    float _e169 = _group_0_binding_0_fs.calm;
    float speed = ((0.25 + (0.5 * _e162)) * (1.0 - (0.7 * _e169)));
    float _e177 = _group_0_binding_0_fs.passed;
    float zoom = (1.0 - (speed * _e177));
    float _e183 = _group_0_binding_0_fs.passed;
    float _e188 = _group_0_binding_0_fs.calm;
    float angle = ((0.12 * _e183) * (1.0 - (0.7 * _e188)));
    vec2 turned = ((mat2x2(vec2(cos(angle), sin(angle)), vec2(-(sin(angle)), cos(angle))) * point) * zoom);
    vec2 _e207 = _group_0_binding_0_fs.size;
    vec2 _e214 = _group_0_binding_0_fs.size;
    vec2 start_2 = ((((turned * short_) + _e207) / vec2(2.0)) / _e214);
    vec4 old = textureLod(_group_0_binding_1_fs, vec2(start_2), 0.0);
    float _e224 = fade(0.05);
    vec3 trail = (((old.xyz * old.w) * _e224) * smoothstep((ring * 0.9), (ring + 0.1), far));
    float size = (ring * 0.95);
    float _e236 = _group_0_binding_0_fs.time;
    float turn = (_e236 * 0.12);
    vec2 spot = ((mat2x2(vec2(cos(turn), -(sin(turn))), vec2(sin(turn), cos(turn))) * point) / vec2(size));
    vec4 _e259 = textureLod(_group_1_binding_0_fs, vec2(((spot / vec2(2.0)) + vec2(0.5))), 0.0);
    vec3 cover_color = _e259.xyz;
    float _e263 = _group_0_binding_0_fs.cover;
    float part = (_e263 * (1.0 - smoothstep((size - (3.0 / short_)), (size + (1.0 / short_)), far)));
    vec3 _e274 = light;
    _fs2p_location0 = vec4(mix(max(_e274, trail), cover_color, part), (1.0 - part));
    return;
}

