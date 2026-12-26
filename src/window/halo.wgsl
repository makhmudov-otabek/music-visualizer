// A glowing ring. The music pushes light out of it, which drifts away.

@fragment
fn picture(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    // From -1 to 1 along the shorter side, with 0 in the middle.
    let short = min(music.size.x, music.size.y);
    let point = (2.0 * pixel.xy - music.size) / short;
    let far = length(point);
    // From the top down the left side, and up again on the right.
    let place = fract((-0.5 * PI - atan2(point.y, point.x)) / (2.0 * PI));
    let note = note_at(place);
    let color = note_light(note);

    let ring = 0.40 + 0.03 * music.pulse;
    let height = bar(place);
    let edge = ring + 0.5 * height;

    // Thin rays inside the shape. They get narrower toward the edge.
    let rays = 0.5 + 0.5 * cos(place * 2.0 * PI * 96.0);
    let along = clamp((far - ring) / max(edge - ring, 0.001), 0.0, 1.0);
    let inside = smoothstep(ring - 0.005, ring + 0.005, far) * smoothstep(edge + 0.01, edge - 0.01, far);
    var light = color * inside * (0.12 + 0.5 * pow(rays, 1.0 + 6.0 * along)) * (0.3 + height);

    // The glowing outline. Where it is steep, the distance to it is shorter than the
    // distance along the ray.
    let slope = (bar(place + 0.004) - bar(place - 0.004)) * 0.5 / (0.008 * 2.0 * PI * max(far, 0.1));
    let away = abs(far - edge) / sqrt(1.0 + slope * slope);
    light += color * (0.004 + 0.008 * height) / (away + 0.006);

    // The ring itself.
    light += color * 0.004 / (abs(far - ring) + 0.004);

    // Every beat sends out a ripple.
    let way = music.since_beat / 0.9;
    if way < 1.0 && music.calm < 0.5 {
        let ripple = ring + way * 0.9;
        light += color * 0.006 * (1.0 - way) / (abs(far - ripple) + 0.008);
    }

    // Older light drifts outward and turns slowly.
    let speed = (0.25 + 0.5 * music.loudness) * (1.0 - 0.7 * music.calm);
    let zoom = 1.0 - speed * music.passed;
    let angle = 0.12 * music.passed * (1.0 - 0.7 * music.calm);
    let turned = mat2x2f(cos(angle), sin(angle), -sin(angle), cos(angle)) * point * zoom;
    let start = (turned * short + music.size) / 2.0 / music.size;
    let old = textureSampleLevel(before, smooth_sampler, start, 0.0);
    let trail = old.rgb * old.a * fade(0.05) * smoothstep(ring * 0.9, ring + 0.1, far);

    // The cover turns slowly inside the ring, like a record.
    let size = ring * 0.95;
    let turn = music.time * 0.12;
    let spot = mat2x2f(cos(turn), -sin(turn), sin(turn), cos(turn)) * point / size;
    let cover_color = textureSampleLevel(song_cover, smooth_sampler, spot / 2.0 + 0.5, 0.0).rgb;
    let part = music.cover * (1.0 - smoothstep(size - 3.0 / short, size + 1.0 / short, far));
    return vec4f(mix(max(light, trail), cover_color, part), 1.0 - part);
}
