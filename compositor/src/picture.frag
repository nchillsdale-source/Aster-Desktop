// SPDX-License-Identifier: GPL-3.0-only
// Last pass, after accessibility filters and before the connector. Normal
// desktop content is sRGB. The floating-point scene also accommodates
// out-of-gamut and over-white values from tagged HDR clients.
uniform mat3 color_matrix;
uniform mat4 curve_r;
uniform mat4 curve_g;
uniform mat4 curve_b;
uniform vec4 picture; // brightness, HDR white in nits (0 = SDR), peak, dither
uniform float calibrated;

vec3 linear_from_srgb(vec3 rgb) {
    vec3 a = abs(rgb);
    return sign(rgb) * mix(a / 12.92, pow((a + 0.055) / 1.055, vec3(2.4)),
                           step(vec3(0.04045), a));
}

vec3 srgb_from_linear(vec3 rgb) {
    rgb = clamp(rgb, 0.0, 1.0);
    return mix(rgb * 12.92, 1.055 * pow(rgb, vec3(1.0 / 2.4)) - 0.055,
               step(vec3(0.0031308), rgb));
}

// SMPTE ST 2084 inverse EOTF. The reference is 10,000 cd/m².
vec3 pq_from_nits(vec3 nits) {
    vec3 p = pow(nits / 10000.0, vec3(2610.0 / 16384.0));
    return pow((3424.0 / 4096.0 + (2413.0 / 128.0) * p)
             / (1.0 + (2392.0 / 128.0) * p), vec3(2523.0 / 32.0));
}

// Piecewise-linear interpolation with the 16 consecutive sample differences.
// Fixed columns also work on ES2 devices without dynamic indexing.
float shape(float c, mat4 slopes) {
    vec4 t = c * 16.0 - vec4(0.0, 1.0, 2.0, 3.0);
    return dot(slopes[0], clamp(t, 0.0, 1.0))
         + dot(slopes[1], clamp(t - 4.0, 0.0, 1.0))
         + dot(slopes[2], clamp(t - 8.0, 0.0, 1.0))
         + dot(slopes[3], clamp(t - 12.0, 0.0, 1.0));
}

vec3 display_color(vec3 rgb) {
    vec3 linear = color_matrix * linear_from_srgb(rgb);
    if (picture.y > 0.0) {
        rgb = pq_from_nits(clamp(linear * picture.y, 0.0, picture.z) * picture.x);
    } else {
        rgb = srgb_from_linear(linear * picture.x);
        if (calibrated > 0.0) {
            rgb = vec3(shape(rgb.r, curve_r), shape(rgb.g, curve_g), shape(rgb.b, curve_b));
        }
    }
    // Spatial noise is fixed to the output. A static desktop never flickers
    // or schedules another frame just to dither a band in a gradient.
    float grain = fract(52.982 * fract(dot(gl_FragCoord.xy, vec2(0.06711, 0.00584))));
    return clamp(rgb + picture.w * (grain - 0.5), 0.0, 1.0);
}
