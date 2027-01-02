// SPDX-License-Identifier: GPL-3.0-only
// Convert client pixels into the common scene before compositing. An HDR
// scene uses signed, extended sRGB in an RGBA16F intermediate, so ordinary
// desktop elements retain their normal blending and SDR white.
uniform mat3 input_matrix;
uniform vec3 input_transfer; // -1 PQ, 0 sRGB or exponent; multiplier; tone map

vec3 scene_color(vec3 rgb) {
    vec3 linear;
    float tf = input_transfer.x;
    if (tf < 0.0) {
        vec3 n = pow(clamp(rgb, 0.0, 1.0), vec3(32.0 / 2523.0));
        vec3 p = max(n - 3424.0 / 4096.0, 0.0)
               / (2413.0 / 128.0 - n * (2392.0 / 128.0));
        linear = 10000.0 * pow(p, vec3(16384.0 / 2610.0));
    } else if (tf == 0.0) {
        vec3 a = abs(rgb);
        linear = sign(rgb) * mix(a / 12.92, pow((a + 0.055) / 1.055, vec3(2.4)),
                                 step(vec3(0.04045), a));
    } else {
        linear = sign(rgb) * pow(abs(rgb), vec3(tf));
    }

    linear = input_matrix * linear * input_transfer.y;
    if (input_transfer.z > 0.0) {
        // SDR fallback. Leave shadows alone and roll highlights toward
        // white with a continuous shoulder and a common gain for RGB.
        float peak = max(linear.r, max(linear.g, linear.b));
        if (peak > 0.65) {
            float mapped = 0.65 + 0.35 * (1.0 - exp(-(peak - 0.65) / 0.35));
            linear *= mapped / peak;
        }
    }
    vec3 v = abs(linear);
    return sign(linear) * mix(12.92 * v, 1.055 * pow(v, vec3(1.0 / 2.4)) - 0.055,
                              step(vec3(0.0031308), v));
}
