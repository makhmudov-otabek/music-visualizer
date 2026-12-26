// A flight through a tunnel. The walls are lit by the notes, and every beat speeds it up.

@fragment
fn picture(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    let short = min(music.size.x, music.size.y);
    let calm = 1.0 - 0.7 * music.calm;
    let screen = (2.0 * pixel.xy - music.size) / short;
    // The far end wanders, as if the tunnel had bends.
    let end = 0.16 * calm * vec2f(sin(music.time * 0.31), cos(music.time * 0.23));
    let point = screen - end;
    let far = max(length(point), 0.001);
    // Low notes are at the bottom, high ones at the top.
    let place = fract((-0.5 * PI - atan2(point.y, point.x)) / (2.0 * PI));
    let height = bar(place);
    let color = note_light(note_at(place));

    // How deep the wall is that can be seen here, and how much of it one pixel shows.
    let depth = 0.6 / far;
    let one_pixel = 2.0 / short * depth / far;
    let along = depth + music.travel;
    // It gets darker toward the end, and right around the viewer.
    let air = exp(-0.38 * depth) * smoothstep(0.0, 0.5, depth);

    // Rings around the wall, and lines along it. Those too thin for the pixels fade.
    let to_ring = abs(fract(along) - 0.5);
    let ring = line(0.5 - to_ring, 0.035, one_pixel);
    let to_edge = abs(fract(place * 32.0) - 0.5);
    let edge = line(0.5 - to_edge, 0.05, 32.0 / (PI * short * far));
    var light = color * (0.10 + 1.3 * height) * (0.9 * ring + 0.45 * edge);

    // Panels between the lines. The stronger a note, the more of them are lit.
    let panel = vec2f(floor(place * 32.0), floor(along));
    let chance = fract(sin(dot(panel, vec2f(12.9898, 78.233))) * 43758.547);
    let lit = smoothstep(chance - 0.1, chance + 0.1, 1.2 * height - 0.05);
    light += color * lit * height * 0.55;

    // Every beat comes out of the depth as a wave of light.
    let way = music.since_beat / 0.7;
    if way < 1.0 && music.calm < 0.5 {
        let wave_depth = 5.0 * (1.0 - way) * (1.0 - way) + 0.3;
        light += color * 0.35 * (1.0 - way) * exp(-3.0 * abs(depth - wave_depth));
    }
    light *= air;
    // Something glows at the end.
    light += note_light(0.0) * (0.002 + 0.012 * music.loudness) / (far * far + 0.01);

    // Older light rushes past.
    let zoom = 1.0 - (0.5 + 2.0 * music.loudness) * calm * music.passed;
    let start = ((point * zoom + end) * short + music.size) / 2.0 / music.size;
    let old = textureSampleLevel(before, smooth_sampler, start, 0.0);
    let trail = old.rgb * old.a * fade(0.002);
    return vec4f(max(light, trail), 1.0);
}

// The light of a line that is `away`, with a soft edge of at least one pixel.
fn line(away: f32, width: f32, one_pixel: f32) -> f32 {
    let wide = max(width, one_pixel);
    return (1.0 - smoothstep(0.3 * wide, wide, away)) * width / wide;
}
