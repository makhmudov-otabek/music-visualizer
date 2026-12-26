// Brings the light of the picture onto the screen, where it can't be brighter than white.

@fragment
fn picture(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    let seen = textureSampleLevel(before, smooth_sampler, pixel.xy / music.size, 0.0);
    let light = seen.rgb;
    let strongest = max(max(light.r, light.g), light.b);
    // More light gets closer to the full color, but never beyond it.
    let cover = 1.0 - exp(-1.6 * strongest);
    let background = music.background.rgb;

    // On a dark background, the brightest places turn white, as if they were hot.
    let dark = 1.0 - smoothstep(0.1, 0.5, dot(background, vec3f(0.33)));
    var hue = light / max(strongest, 0.0001);
    hue = mix(hue, vec3f(1.0), 0.65 * dark * pow(cover, 6.0));
    var color = mix(background, hue, cover);
    // Pictures such as a cover keep their own colors.
    color = mix(color, seen.rgb, 1.0 - clamp(seen.a, 0.0, 1.0));

    // The title of the song at the bottom, with a shadow so that it can always be read.
    let size = vec2f(textureDimensions(song_caption));
    let short = min(music.size.x, music.size.y);
    let corner = floor(vec2f((music.size.x - size.x) / 2.0, music.size.y - size.y - 0.03 * short));
    let at = pixel.xy - corner;
    let shadow = max(written(at - 1.5).a, max(written(at + 1.5).a, written(at + vec2f(-1.5, 1.5)).a));
    color = mix(color, background, 0.7 * shadow * music.caption);
    let letter = written(at);
    let ink = mix(vec3f(0.02), letter.rgb, dark);
    color = mix(color, ink, 0.9 * letter.a * music.caption);

    // A little noise hides the steps between similar dark colors.
    let noise = fract(52.9829189 * fract(dot(pixel.xy, vec2f(0.06711056, 0.00583715)))) - 0.5;
    return vec4f(max(color + noise / 400.0 * sqrt(color + 0.002), vec3f(0.0)), 1.0);
}

// The title at a place in pixels.
fn written(at: vec2f) -> vec4f {
    if any(at < vec2f(0.0)) || any(at >= vec2f(textureDimensions(song_caption))) {
        return vec4f(0.0);
    }
    return textureLoad(song_caption, vec2u(at), 0);
}
