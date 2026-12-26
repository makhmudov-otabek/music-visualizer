// Shared by all shaders. This text is added to the end of each of them.

struct Music {
    // The size of the picture in pixels.
    size: vec2f,
    // Seconds since the start, and since the last picture.
    time: f32,
    passed: f32,
    // 1 on the beat, then falls to 0.
    pulse: f32,
    since_beat: f32,
    // How much is going on, from 0 to 1.
    loudness: f32,
    // 1 if everything should move less.
    calm: f32,
    // The light of low, middle and high notes, and of the background.
    colors: array<vec4f, 3>,
    background: vec4f,
    // Read these with bar() and wave().
    bars: array<vec4f, 32>,
    waves: array<vec4f, 64>,
    // Grows with time, faster when the music is loud and on the beat.
    travel: f32,
    // How visible the cover and the title of the song are, from 0 to 1.
    cover: f32,
    caption: f32,
    unused: f32,
}

@group(0) @binding(0) var<uniform> music: Music;
// The picture before this one. Where its fourth number is less than 1, that part of it is
// already in the colors of the screen instead of light.
@group(0) @binding(1) var before: texture_2d<f32>;
@group(0) @binding(2) var smooth_sampler: sampler;
// The cover of the song, which is a square, and its title.
@group(1) @binding(0) var song_cover: texture_2d<f32>;
@group(1) @binding(1) var song_caption: texture_2d<f32>;

const PI = 3.14159265;

// One triangle that is big enough to cover the whole picture.
@vertex
fn cover(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    return vec4f(corner, 0.0, 1.0);
}

// The height of the bar at a place from 0, the left side, to 1. Low notes are in the
// middle.
fn bar(place: f32) -> f32 {
    let at = clamp(place * 128.0 - 0.5, 0.0, 126.999);
    let i = u32(at);
    let next = i + 1u;
    let start = music.bars[i / 4u][i % 4u];
    let to = music.bars[next / 4u][next % 4u];
    return mix(start, to, smoothstep(0.0, 1.0, fract(at)));
}

// The shape of the sound, from -1 to 1, at a place from 0 to 1.
fn wave(place: f32) -> f32 {
    let at = clamp(place, 0.0, 1.0) * 254.999;
    let i = u32(at);
    let next = i + 1u;
    let start = music.waves[i / 4u][i % 4u];
    let to = music.waves[next / 4u][next % 4u];
    return mix(start, to, fract(at));
}

// The note, from 0 to 1, that belongs to a place.
fn note_at(place: f32) -> f32 {
    return abs(place - 0.5) * 2.0;
}

// On a beat, all colors shift a little toward the color of high notes.
fn note_light(note: f32) -> vec3f {
    let at = clamp(note + 0.3 * music.pulse, 0.0, 1.0) * 2.0;
    let low = mix(music.colors[0].rgb, music.colors[1].rgb, min(at, 1.0));
    return mix(low, music.colors[2].rgb, max(at - 1.0, 0.0));
}

// The part of something that is left after the last picture, if `left` of it is left
// after a second. This keeps the speed the same on slow and fast screens.
fn fade(left: f32) -> f32 {
    return pow(left, music.passed);
}
