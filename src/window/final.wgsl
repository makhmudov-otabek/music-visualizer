// Brings the light of the picture onto the screen, where it can't be brighter than white.

@fragment
fn picture(@builtin(position) pixel: vec4f) -> @location(0) vec4f {
    let light = textureSampleLevel(before, smooth_sampler, pixel.xy / music.size, 0.0).rgb;
    let strongest = max(max(light.r, light.g), light.b);
    // More light gets closer to the full color, but never beyond it.
    let cover = 1.0 - exp(-1.6 * strongest);
    let background = music.background.rgb;

    // On a dark background, the brightest places turn white, as if they were hot.
    let dark = 1.0 - smoothstep(0.1, 0.5, dot(background, vec3f(0.33)));
    var hue = light / max(strongest, 0.0001);
    hue = mix(hue, vec3f(1.0), 0.65 * dark * pow(cover, 6.0));
    let color = mix(background, hue, cover);

    // A little noise hides the steps between similar dark colors.
    let noise = fract(52.9829189 * fract(dot(pixel.xy, vec2f(0.06711056, 0.00583715)))) - 0.5;
    return vec4f(max(color + noise / 400.0 * sqrt(color + 0.002), vec3f(0.0)), 1.0);
}
