// Home's scene: this computer in the middle of a plate, the computers it can
// reach standing on rings around it. Ported from the prototype's fragment
// shader (docs/design/orbitdesk.html); the camera is the one scene.rs uses
// to put the names over it.

struct Uniforms {
    mid: vec2f,
    zoom: f32,
    pitch: f32,
    dist: f32,
    spin: f32,
    night: f32,
    n: i32,
    aa: i32,
    mark: vec3f,
    stage: vec3f,
    plate: vec3f,
    coral: vec3f,
    dev: array<vec4f, 16>,
    look: array<vec4f, 16>,
}

const LIGHT = vec3f(-0.45597, 0.78758, 0.41452);

// As GLSL's smoothstep, also when `a` is above `b`.
fn ss(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

struct Hit {
    t: f32,
    far: f32,
    normal: vec3f,
}

fn box_hit(p: vec3f, d: vec3f, h: vec3f) -> Hit {
    let m = 1.0 / d;
    let k = abs(m) * h;
    let a = -m * p - k;
    let b = -m * p + k;
    let t = max(max(a.x, a.y), a.z);
    let u = min(min(b.x, b.y), b.z);
    if (t > u || u < 0.0) {
        return Hit(-1.0, -1.0, vec3f(0.0));
    }
    return Hit(t, u, -sign(d) * step(a.yzx, a.xyz) * step(a.zxy, a.xyz));
}

// A puck of radius `radius` between `y0` and `y1`.
fn disc_hit(p: vec3f, d: vec3f, radius: f32, y0: f32, y1: f32) -> Hit {
    var t = (y1 - p.y) / d.y;
    let q = p.xz + d.xz * t;
    if (t > 0.0 && dot(q, q) < radius * radius) {
        return Hit(t, t, vec3f(0.0, 1.0, 0.0));
    }
    let a = dot(d.xz, d.xz);
    let b = dot(p.xz, d.xz);
    let c = dot(p.xz, p.xz) - radius * radius;
    let h = b * b - a * c;
    if (h < 0.0) {
        return Hit(-1.0, -1.0, vec3f(0.0));
    }
    t = (-b - sqrt(h)) / a;
    let y = p.y + d.y * t;
    if (t < 0.0 || y < y0 || y > y1) {
        return Hit(-1.0, -1.0, vec3f(0.0));
    }
    let side = (p.xz + d.xz * t) / radius;
    return Hit(t, t, vec3f(side.x, 0.0, side.y));
}

fn turn(v: vec3f, a: f32) -> vec3f {
    let c = cos(a);
    let s = sin(a);
    return vec3f(c * v.x - s * v.z, v.y, s * v.x + c * v.z);
}

// How lit the plate is at `p`: the screens shade it.
fn lit(p: vec3f) -> f32 {
    var k = 1.0;
    for (var i = 0; i < uniforms.n; i++) {
        let e = uniforms.dev[i];
        let lift = select(0.0, 0.2, i == 0);
        let q = turn(p - vec3f(e.x, lift, e.y), e.w) / e.z;
        if (dot(q.xz, q.xz) > 3.2) {
            continue;
        }
        let l = turn(LIGHT, e.w);
        let t = -q.z / l.z;
        if (t > 0.0) {
            let w = q + l * t;
            let g = abs(w.xy - vec2f(0.0, 0.64)) - vec2f(0.5, 0.31);
            let s = length(max(g, vec2f(0.0))) + min(max(g.x, g.y), 0.0);
            let f = 0.02 + 0.09 * t;
            k = min(k, mix(1.0, ss(-f, f, s), 0.62));
        }
        k = min(k, mix(0.5, 1.0, ss(0.12, 0.42, length(q.xz * vec2f(0.8, 1.2)))));
    }
    return k;
}

fn scene(px: vec2f) -> vec3f {
    let u = (px - uniforms.mid) / uniforms.zoom;
    let sp = sin(uniforms.pitch);
    let cp = cos(uniforms.pitch);
    let ro = vec3f(0.0, sp, cp) * uniforms.dist;
    let rd = normalize(vec3f(u.x, 0.0, 0.0) + vec3f(0.0, cp, -sp) * u.y + vec3f(0.0, -sp, -cp) * 2.6);
    let night = uniforms.night;
    let top = uniforms.plate;
    var col = uniforms.stage * (1.06 - 0.22 * length((px - nsh.size * 0.5) / nsh.size));
    var nearest = 1e9;
    // Where the screens shade the scene, and how dark they may make it there
    // (1: not at all). One place calls `lit`, see `shade`.
    var shade_at = vec3f(0.0);
    var darkest = 1.0;

    // The plate.
    let plate = disc_hit(ro, rd, 5.35, -0.42, 0.0);
    if (plate.t > 0.0) {
        nearest = plate.t;
        let p = ro + rd * plate.t;
        if (plate.normal.y > 0.5) {
            let r = length(p.xz);
            let a = atan2(p.x, p.z) - uniforms.spin;
            col = top * (1.08 - 0.05 * r);
            for (var i = 0; i < 3; i++) {
                var ring = 4.6;
                if (i == 0) {
                    ring = 2.15;
                } else if (i == 1) {
                    ring = 3.35;
                }
                let d = r - ring;
                let f = 0.012 * r;
                let side = dot(normalize(p.xz), normalize(LIGHT.xz));
                col *= 1.0 - 0.38 * ss(0.045 + f, 0.028, abs(d));
                col += vec3f(0.16, 0.2, 0.2) * (1.0 - 0.5 * night) * ss(0.03, 0.0, abs(d - 0.05 * sign(side))) * abs(side);
            }
            let k = abs(fract(a * 60.0 / 6.28318) - 0.5) * 2.0;
            if (r > 5.02 && r < 5.2) {
                col += vec3f(0.16 * ss(0.86, 0.95, k));
            }
            if (r > 5.27) {
                col += vec3f(0.09);
            }
            // The ring under the chosen computer.
            let m = length(p.xz - uniforms.mark.xy);
            col = mix(col, uniforms.coral, uniforms.mark.z * ss(0.03, 0.0, abs(m - 0.56) - 0.022));
            shade_at = p;
            darkest = 0.52;
        } else {
            col = top * (0.42 + 0.3 * max(dot(plate.normal, LIGHT), 0.0));
        }
    }

    // The coral stand this computer is on.
    let stand = disc_hit(ro, rd, 1.02, 0.0, 0.2);
    if (stand.t > 0.0 && stand.t < nearest) {
        nearest = stand.t;
        let p = ro + rd * stand.t;
        col = uniforms.coral;
        darkest = 1.0;
        let r = length(p.xz);
        if (stand.normal.y > 0.5) {
            col *= 1.02;
            if (abs(r - 0.9) < 0.018) {
                col *= 0.8;
            }
            shade_at = p;
            darkest = 0.55;
        } else {
            col *= 0.5 + 0.42 * max(dot(stand.normal, LIGHT), 0.0);
        }
        col *= 1.0 - 0.14 * night;
    }
    if (darkest < 1.0) {
        col *= mix(darkest, 1.0, lit(shade_at));
    }

    // The computers: a screen, its neck and its foot.
    for (var i = 0; i < uniforms.n; i++) {
        let e = uniforms.dev[i];
        let base = vec3f(e.x, select(0.0, 0.2, i == 0), e.y);
        let centre = base + vec3f(0.0, 0.48 * e.z, 0.0) - ro;
        let along = dot(centre, rd);
        if (dot(centre, centre) - along * along > 0.62 * e.z * e.z) {
            continue;
        }
        let p = turn(ro - base, e.w) / e.z;
        let d = turn(rd, e.w);
        let k = uniforms.look[i];
        var body = vec3f(0.93, 0.925, 0.89);
        if (k.w < 0.5) {
            body = vec3f(0.40, 0.50, 0.52);
        }
        body *= 1.0 - 0.22 * night;
        for (var j = 0; j < 3; j++) {
            var at = vec3f(0.0, 0.02, 0.0);
            var half_size = vec3f(0.22, 0.02, 0.15);
            if (j == 0) {
                at = vec3f(0.0, 0.64, 0.0);
                half_size = vec3f(0.5, 0.31, 0.035);
            } else if (j == 1) {
                at = vec3f(0.0, 0.2, -0.045);
                half_size = vec3f(0.05, 0.2, 0.02);
            }
            let s = box_hit(p - at, d, half_size);
            if (s.t < 0.0 || s.t * e.z > nearest) {
                continue;
            }
            nearest = s.t * e.z;
            let normal = turn(s.normal, -e.w);
            let w = p + d * s.t - at;
            col = body * (0.42 + 0.62 * max(dot(normal, LIGHT), 0.0));
            if (j == 0 && s.normal.z > 0.5) {
                let f = w.xy / half_size.xy;
                let g = abs(w.xy) - vec2f(0.465, 0.275);
                if (max(g.x, g.y) < 0.0) {
                    let y = f.y * 0.5 + 0.5;
                    if (k.w < 0.5) {
                        // Off.
                        col = vec3f(0.10, 0.17, 0.19) * (1.0 - 0.12 * night) + vec3f(0.03 * step(f.x + f.y * 0.6, 0.1));
                    } else {
                        col = mix(k.rgb * 0.62, min(k.rgb * 1.12 + vec3f(0.06), vec3f(1.0)), y);
                        let hill = 0.34 + 0.12 * sin(f.x * 2.6 + k.r * 9.0);
                        col = mix(col, k.rgb * 0.42, ss(0.012, -0.012, y - hill));
                        col = mix(col, vec3f(0.06, 0.13, 0.15), step(y, 0.085));
                        if (k.w > 1.5) {
                            // A session is open: a window on the screen.
                            let z = abs(f - vec2f(0.08, 0.18)) - vec2f(0.5, 0.42);
                            if (max(z.x, z.y) < 0.0) {
                                if (z.y > -0.14 && f.y > 0.18) {
                                    col = vec3f(0.80, 0.86, 0.85);
                                } else {
                                    col = vec3f(0.97);
                                }
                            }
                        }
                        col += vec3f(0.07 * step(f.x + f.y * 0.6, -0.25));
                    }
                } else if (k.w > 1.5) {
                    col = uniforms.coral;
                }
            }
        }
    }
    return col;
}

fn shade(uv: vec2f) -> vec4f {
    // In points, with "up" positive about the camera's middle.
    var p = uv * nsh.size;
    p.y = 2.0 * uniforms.mid.y - p.y;
    let off = 0.25 / nsh.scale;
    // 1, 2 or 4 samples of the one call of `scene`. Direct3D's compiler writes
    // a function out again at every call, and seven copies of the scene took it
    // many seconds to build, with nothing on screen meanwhile.
    let count = select(select(4, 2, uniforms.aa == 2), 1, uniforms.aa <= 1);
    var c = vec3f(0.0);
    for (var s = 0; s < count; s++) {
        var at = vec2f(0.0);
        if (count == 2) {
            at = select(vec2f(off, -off), vec2f(-off, off), s == 0);
        } else if (count == 4) {
            at = vec2f(select(-off, off, s == 1 || s == 3), select(-off, off, s >= 2));
        }
        c += scene(p + at);
    }
    return vec4f(c / f32(count), 1.0);
}
