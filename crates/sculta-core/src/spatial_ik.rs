//! Fixed-length IK. Recursively split a reachable chain into a triangle
//! (one link, remaining reach, target). The pole selects the bend plane.
use crate::animation::Keyframe;
use crate::motion::{key, sample, wrap};
type V = [f64; 3];
type Mat = [V; 3];
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn plus(a: V, b: V, s: f64) -> V {
    std::array::from_fn(|i| a[i] + s * b[i])
}
fn unit(v: V) -> V {
    let d = norm(v);
    v.map(|x| x / d)
}
const I: Mat = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
fn swing(a: V, b: V, normal: V) -> Mat {
    let v = cross(a, b);
    let c = dot(a, b).clamp(-1., 1.);
    let s = norm(v);
    let axis = if s > 1e-12 {
        unit(v)
    } else if c >= 0. {
        return I;
    } else if dot(a, normal).abs() < 0.999 {
        unit(cross(a, normal))
    } else {
        unit(cross(a, if a[0].abs() < 0.8 { I[0] } else { I[1] }))
    };
    // Column vectors of Rodrigues' rotation.
    I.map(|e| {
        plus(
            plus(e.map(|x| x * c), cross(axis, e), s),
            axis,
            (1. - c) * dot(axis, e),
        )
    })
}
fn local_angles(parent: Mat, world: Mat, last: V) -> V {
    let [x, y, z] = world.map(|e| parent.map(|p| dot(p, e)));
    let h = libm::hypot(x[0], x[1]);
    let yaw = if h > 1e-10 {
        libm::atan2(x[1], x[0])
    } else {
        libm::atan2(-y[0], y[1])
    };
    let pitch = libm::atan2(-x[2], h);
    let roll = if h > 1e-10 { libm::atan2(y[2], z[2]) } else { 0. };
    let a = [roll, pitch, yaw].map(f64::to_degrees);
    let near = |r: V| -> V { std::array::from_fn(|j| last[j] + wrap(r[j] - last[j])) };
    let one = near(a);
    let two = near([a[0] + 180., 180. - a[1], a[2] + 180.]);
    if norm(plus(one, last, -1.)) <= norm(plus(two, last, -1.)) {
        one
    } else {
        two
    }
}
pub(crate) fn solve(links: &[V], pole: V, rows: &[Vec<f64>]) -> Result<Vec<Vec<Keyframe>>, String> {
    let lens: Vec<_> = links.iter().copied().map(norm).collect();
    if lens
        .iter()
        .any(|d| !d.is_finite() || !(1e-8..=1e9).contains(d))
    {
        return Err("ik chain has an invalid or zero length link".into());
    }
    let n = links.len();
    let mut bounds = vec![(0., 0.); n + 1];
    let mut longest = 0_f64;
    for i in (0..n).rev() {
        longest = longest.max(lens[i]);
        let total = bounds[i + 1].1 + lens[i];
        bounds[i] = ((2. * longest - total).max(0.), total);
    }
    let mut result = vec![vec![]; n];
    let mut last = vec![[0.; 3]; n];
    for f in rows[0][0] as i64..=rows[rows.len() - 1][0] as i64 {
        let t = f as f64;
        let mut delta: V = std::array::from_fn(|j| sample(rows, t, j + 1));
        let r = norm(delta);
        let tol = 1e-7 * bounds[0].1;
        if !r.is_finite() || r < 1e-9 || r < bounds[0].0 - tol || r > bounds[0].1 + tol {
            return Err(format!("ik chain unreachable at frame {f}"));
        }
        let perp = cross(unit(delta), unit(pole));
        if norm(perp) < 1e-8 {
            return Err(format!("ik pole aligned with target at frame {f}"));
        }
        let normal = unit(perp);
        let mut parent = I;
        for i in 0..n {
            let d = norm(delta);
            if d < 1e-12 {
                return Err(format!("ik singular fold at frame {f}"));
            }
            let l = lens[i];
            let u = unit(delta);
            let dir = if i + 1 == n {
                u
            } else {
                let (min, max) = bounds[i + 1];
                let lo = min.max((d - l).abs());
                let hi = max.min(d + l);
                // Distribute slack over the suffix. Clamp to the triangle
                // inequality and to the suffix's inner and outer radii.
                let frac = (n - i - 2) as f64 / (n - i + 1) as f64;
                let next = (max - (max + l - d) * frac).max(lo).min(hi);
                let c = ((d * d + l * l - next * next) / (2. * d * l)).clamp(-1., 1.);
                unit(plus(
                    u.map(|x| x * c),
                    cross(normal, u),
                    (1. - c * c).sqrt(),
                ))
            };
            delta = plus(delta, dir, -l);
            let world = swing(unit(links[i]), dir, normal);
            last[i] = local_angles(parent, world, last[i]);
            result[i].push(key(t, last[i]));
            parent = world;
        }
        if norm(delta) > tol * 1.01 {
            return Err(format!("ik residual too large at frame {f}"));
        }
    }
    Ok(result)
}
