// The shape of the sound across the middle. Its light rises and sinks in curtains.

@fragment
fn picture(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    let place = pixel.x / music.size.x;
    // From -1, the bottom, to 1, the top.
    let up = 1.0 - 2.0 * pixel.y / music.size.y;
    let one_pixel = 2.0 / music.size.y;
    let shape = music.size.x / music.size.y;
    let speed = 1.0 - 0.7 * music.calm;

    // The line. Where it is steep, the distance to it is shorter than straight up.
    let line = 0.42 * wave(place);
    let step = 1.0 / 256.0;
    let slope = 0.42 * (wave(place + step) - wave(place - step)) / (4.0 * step * shape);
    let away = abs(up - line) / sqrt(1.0 + slope * slope);
    let height = bar(place);
    let color = note_light(note_at(place));
    let line_light = color * (0.006 + 0.012 * height + 0.003 * music.pulse) / (away + 2.0 * one_pixel + 0.004);

    // Older light moves away from the middle, faster where the music is stronger, and
    // sways to the sides.
    let side = sign(up);
    let flow = side * (0.18 + 0.7 * height) * speed;
    let sway = 0.05 * sin(up * 5.0 + music.time * 0.7 * speed + 4.0 * place)
        + 0.03 * sin(up * 11.0 - music.time * 1.1 * speed + 9.0 * place);
    let from_up = up - flow * music.passed;
    let from_place = place - sway * speed * music.passed;
    let start = vec2f(from_place, (1.0 - from_up) / 2.0);
    let old = textureSampleLevel(before, smooth_sampler, start, 0.0);
    // Curtains hang in folds.
    let folds = 0.75 + 0.25 * sin(place * 70.0 * shape + 3.0 * sin(up * 2.0 + music.time * 0.4 * speed));
    let trail = old.rgb * old.a * fade(mix(0.03, 0.22, folds * (0.4 + 0.6 * height)));

    // Keep the bright line itself out of the curtains, or they would be too bright.
    let glow = min(line_light, vec3f(3.0));
    return vec4f(max(glow, trail), 1.0);
}
