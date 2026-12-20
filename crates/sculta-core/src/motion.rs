//! Ordered, deterministic animation baking. All calculations are in Sculta
//! coordinates before the glTF axis and unit conversion.
use crate::animation::{
    eval_curve, Action, AnimPath, FCurve, Interpolation, Keyframe, SceneTimeline,
};
use crate::rig::RigOp;
use std::collections::BTreeMap;

type Rows = Vec<Vec<f64>>;
type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Debug)]
pub enum Motion {
    Layers {
        output: String,
        layers: Vec<String>,
        weights: Rows,
        looped: bool,
    },
    Chain {
        clip: String,
        chain: Vec<String>,
        tip: [f64; 3],
        pole: [f64; 3],
        targets: Rows,
    },
    Blend {
        output: String,
        first: String,
        second: String,
        weights: Rows,
        looped: bool,
    },
    Ik {
        clip: String,
        base: String,
        child: String,
        plane: String,
        tip: [f64; 2],
        bend: f64,
        targets: Rows,
    },
    Limit {
        clip: String,
        target: String,
        path: AnimPath,
        axis: usize,
        min: f64,
        max: f64,
    },
}

fn check_rows(rows: &Rows, width: usize) -> bool {
    rows.len() >= 2
        && rows.iter().all(|r| {
            r.len() == width
                && r.iter().all(|x| x.is_finite())
                && r[0].fract() == 0.
                && r[0].abs() < 1e9
        })
        && rows.windows(2).all(|p| p[0][0] < p[1][0])
        && rows[rows.len() - 1][0] - rows[0][0] <= 10000.
}
impl Motion {
    pub fn validate(&self) -> Result<()> {
        let id = |s: &String| !s.trim().is_empty() && s.len() <= 128;
        let names = |v: &Vec<String>, max| {
            (2..=max).contains(&v.len())
                && v.iter().all(id)
                && v.iter().collect::<std::collections::BTreeSet<_>>().len() == v.len()
        };
        let ok = match self {
            Self::Layers {
                output,
                layers,
                weights,
                ..
            } => {
                id(output)
                    && names(layers, 16)
                    && check_rows(weights, layers.len() + 1)
                    && weights.iter().all(|r| {
                        r[1..].iter().all(|x| (0.0..=1.0).contains(x))
                            && r[1..].iter().sum::<f64>() > 1e-10
                    })
            }
            Self::Chain {
                clip,
                chain,
                tip,
                pole,
                targets,
            } => {
                id(clip)
                    && names(chain, 64)
                    && [tip, pole].iter().all(|v| {
                        v.iter().all(|x| x.is_finite() && x.abs() <= 1e9)
                            && v.iter().any(|x| x.abs() > 1e-8)
                    })
                    && check_rows(targets, 4)
            }
            Self::Blend {
                output,
                first,
                second,
                weights,
                ..
            } => {
                id(output)
                    && id(first)
                    && id(second)
                    && check_rows(weights, 2)
                    && weights.iter().all(|r| (0.0..=1.0).contains(&r[1]))
            }
            Self::Ik {
                clip,
                base,
                child,
                tip,
                bend,
                targets,
                plane,
            } => {
                id(clip)
                    && id(base)
                    && id(child)
                    && base != child
                    && matches!(plane.as_str(), "xy" | "xz" | "yz")
                    && bend.abs() == 1.
                    && libm::hypot(tip[0], tip[1]).is_finite()
                    && libm::hypot(tip[0], tip[1]) > 1e-9
                    && check_rows(targets, 3)
            }
            Self::Limit {
                clip,
                target,
                axis,
                min,
                max,
                ..
            } => {
                id(clip)
                    && id(target)
                    && *axis < 3
                    && min.is_finite()
                    && max.is_finite()
                    && min <= max
            }
        };
        if ok {
            Ok(())
        } else {
            Err("invalid animation name, axis, range, influence or frame sequence".into())
        }
    }
}
pub(crate) fn sample(rows: &[Vec<f64>], frame: f64, col: usize) -> f64 {
    let i = rows.partition_point(|r| r[0] <= frame);
    if i == 0 {
        return rows[0][col];
    }
    if i == rows.len() {
        return rows[i - 1][col];
    }
    let (a, b) = (&rows[i - 1], &rows[i]);
    a[col] + (b[col] - a[col]) * (frame - a[0]) / (b[0] - a[0])
}
pub(crate) fn key(frame: f64, value: [f64; 3]) -> Keyframe {
    Keyframe {
        frame,
        value,
        interp: Interpolation::Linear,
    }
}
fn action<'a>(clips: &'a [Action], name: &str) -> Result<&'a Action> {
    clips
        .iter()
        .find(|a| a.name == name)
        .ok_or_else(|| format!("unknown animation '{name}'"))
}
fn shapes<'a>(ops: &'a [RigOp], extra: &'a [RigOp], name: &str) -> BTreeMap<&'a str, &'a Rows> {
    ops.iter()
        .chain(extra)
        .filter_map(|op| match op {
            RigOp::Curve(n, p, rows) if n == name => Some((p.as_str(), rows)),
            _ => None,
        })
        .collect()
}
fn duration(a: &Action, morphs: &BTreeMap<&str, &Rows>, start: f64) -> Result<f64> {
    let mut end = start;
    for f in a
        .curves
        .iter()
        .flat_map(|c| c.keys.iter().map(|k| k.frame))
        .chain(morphs.values().flat_map(|rows| rows.iter().map(|r| r[0])))
    {
        if f < start {
            return Err("nla source precedes frame_start".into());
        }
        end = end.max(f);
    }
    if end <= start {
        return Err("nla requires nonempty source actions".into());
    }
    Ok(end - start)
}

fn mix(
    first: &Action,
    second: &Action,
    ops: &[RigOp],
    extra: &[RigOp],
    start: f64,
    weights: &Rows,
    mut output: Action,
) -> Result<(Action, Vec<RigOp>)> {
    let ma = shapes(ops, extra, &first.name);
    let mb = shapes(ops, extra, &second.name);
    let da = duration(first, &ma, start)?;
    let db = duration(second, &mb, start)?;
    let end = weights[weights.len() - 1][0];
    if weights[0][0] != start {
        return Err("nla influence must begin at frame_start".into());
    }
    if first.curves.len() != second.curves.len() || !ma.keys().eq(mb.keys()) {
        return Err("nla sources must have matching tracks".into());
    }
    let frames: Vec<_> = (0..=(end - start) as usize)
        .map(|i| {
            let f = start + i as f64;
            let u = (f - start) / (end - start);
            (f, start + u * da, start + u * db, sample(weights, f, 1))
        })
        .collect();
    if frames.len().saturating_mul(first.curves.len() + ma.len()) > 1_000_000 {
        return Err("nla sample budget exceeded".into());
    }
    for a in &first.curves {
        let b = second
            .curves
            .iter()
            .find(|c| c.target == a.target && c.path == a.path)
            .ok_or("nla track mismatch")?;
        let keys = frames
            .iter()
            .map(|&(f, ta, tb, w)| {
                let l = eval_curve(&a.keys, ta);
                let r = eval_curve(&b.keys, tb);
                key(f, std::array::from_fn(|j| l[j] + (r[j] - l[j]) * w))
            })
            .collect();
        output.curves.push(FCurve {
            target: a.target.clone(),
            path: a.path,
            keys,
        });
    }
    let mut curves = Vec::new();
    for (part, a) in ma {
        let b = mb[part];
        let width = a[0].len();
        if width > 257 || a.iter().chain(b).any(|r| r.len() != width) {
            return Err("nla morph width mismatch".into());
        }
        let mut keys = Vec::with_capacity(frames.len());
        for &(f, ta, tb, w) in &frames {
            let mut row = vec![f];
            for j in 1..width {
                let x = sample(a, ta, j);
                let y = sample(b, tb, j);
                row.push((x + (y - x) * w).clamp(0., 1.));
            }
            keys.push(row)
        }
        curves.push(RigOp::Curve(output.name.clone(), part.into(), keys));
    }
    Ok((output, curves))
}

pub(crate) fn wrap(angle: f64) -> f64 {
    (angle + 180.).rem_euclid(360.) - 180.
}

// The target and both offsets are expressed in the base joint's parent
// frame, relative to the shoulder. The hinge angle is relative to rest.
fn solve(
    upper: [f64; 3],
    tip: [f64; 2],
    plane: &str,
    bend: f64,
    rows: &Rows,
) -> Result<[Vec<Keyframe>; 2]> {
    let (x, y, axis, sign) = match plane {
        "xy" => (0, 1, 2, 1.),
        "xz" => (0, 2, 1, -1.),
        _ => (1, 2, 0, 1.),
    };
    let (l1, l2) = (libm::hypot(upper[x], upper[y]), libm::hypot(tip[0], tip[1]));
    if l1 <= 1e-9 || upper[axis].abs() > 1e-6 {
        return Err("ik child offset must lie in the solve plane".into());
    }
    let rest = libm::atan2(upper[y], upper[x]);
    let rest_joint = libm::atan2(tip[1], tip[0]) - rest;
    let mut out: [Vec<Keyframe>; 2] = [vec![], vec![]];
    let mut last = [0., 0.];
    for f in rows[0][0] as i64..=rows[rows.len() - 1][0] as i64 {
        let frame = f as f64;
        let a = sample(rows, frame, 1);
        let b = sample(rows, frame, 2);
        let radius = libm::hypot(a, b);
        if radius < 1e-9 || radius > l1 + l2 + 1e-6 || radius < (l1 - l2).abs() - 1e-6 {
            return Err(format!("ik target unreachable at frame {frame}"));
        }
        let cosine = (radius * radius - l1 * l1 - l2 * l2) / (2. * l1 * l2);
        let elbow = bend * libm::acos(cosine.clamp(-1., 1.));
        let (sin, cos) = libm::sincos(elbow);
        let base = libm::atan2(b, a) - libm::atan2(l2 * sin, l1 + l2 * cos);
        for (i, angle) in [base - rest, elbow - rest_joint].into_iter().enumerate() {
            let mut v = [0.; 3];
            last[i] += wrap(sign * angle.to_degrees() - last[i]);
            v[axis] = last[i];
            out[i].push(key(frame, v));
        }
    }
    Ok(out)
}

pub(crate) fn bake(
    actions: &[Action],
    ops: &[RigOp],
    timeline: SceneTimeline,
    offset: impl Fn(&str, &str) -> Result<[f64; 3]>,
) -> Result<(Vec<Action>, Vec<RigOp>)> {
    let mut clips = actions.to_vec();
    let mut extra = Vec::new();
    for op in ops {
        let RigOp::Motion(m) = op else { continue };
        m.validate()?;
        match m {
            Motion::Layers {
                output,
                layers,
                weights,
                looped,
            } => {
                let start = timeline.frame_start;
                if weights[0][0] != start || clips.iter().any(|c| &c.name == output) {
                    return Err("nla needs a fresh output and keys from frame_start".into());
                }
                let end = weights[weights.len() - 1][0];
                let sources = layers
                    .iter()
                    .map(|name| action(&clips, name))
                    .collect::<Result<Vec<_>>>()?;
                let count = sources[0].curves.len() + shapes(ops, &extra, &layers[0]).len();
                if (end - start + 1.) as usize * count * layers.len() > 4_000_000 {
                    return Err("nla layer budget exceeded".into());
                }
                // Cache per-frame weights. Accumulate a running weighted
                // average without exporting intermediate clips. Resample
                // before normalization so zero-prefix layers can fade in.
                let samples: Rows = (0..=(end - start) as usize)
                    .map(|i| {
                        (1..=layers.len())
                            .map(|k| sample(weights, start + i as f64, k))
                            .collect()
                    })
                    .collect();
                let mut current = sources[0].clone();
                let mut combined = extra.clone();
                for (j, src) in sources.iter().enumerate().skip(1) {
                    let keys: Rows = samples
                        .iter()
                        .enumerate()
                        .map(|(i, row)| {
                            let total: f64 = row[..=j].iter().sum();
                            vec![
                                start + i as f64,
                                if total > 0. { row[j] / total } else { 0. },
                            ]
                        })
                        .collect();
                    let out = Action {
                        name: output.clone(),
                        looped: *looped,
                        curves: vec![],
                    };
                    let (next, curves) = mix(&current, src, ops, &combined, start, &keys, out)?;
                    combined.truncate(extra.len());
                    combined.extend(curves);
                    current = next;
                }
                clips.push(current);
                extra = combined;
            }
            Motion::Chain {
                clip,
                chain,
                tip,
                pole,
                targets,
            } => {
                let a = clips
                    .iter_mut()
                    .find(|a| &a.name == clip)
                    .ok_or("unknown ik chain clip")?;
                if targets[0][0] != timeline.frame_start {
                    return Err("ik chain must begin at frame_start".into());
                }
                if a.curves.iter().any(|c| {
                    chain.contains(&c.target)
                        && (c.path == AnimPath::Scale
                            || (c.target != chain[0] && c.path == AnimPath::Location))
                }) {
                    return Err("ik requires constant bone lengths".into());
                }
                let mut links = chain
                    .windows(2)
                    .map(|p| offset(&p[0], &p[1]))
                    .collect::<Result<Vec<_>>>()?;
                links.push(*tip);
                let solved = crate::spatial_ik::solve(&links, *pole, targets)?;
                a.curves
                    .retain(|c| c.path != AnimPath::RotationEuler || !chain.contains(&c.target));
                for (name, keys) in chain.iter().zip(solved) {
                    a.curves.push(FCurve {
                        target: name.clone(),
                        path: AnimPath::RotationEuler,
                        keys,
                    });
                }
            }
            Motion::Blend {
                output,
                first,
                second,
                weights,
                looped,
            } => {
                if clips.iter().any(|a| &a.name == output) {
                    return Err("nla output already exists".into());
                }
                let out = Action {
                    name: output.clone(),
                    looped: *looped,
                    curves: vec![],
                };
                let (clip, shapes) = mix(
                    action(&clips, first)?,
                    action(&clips, second)?,
                    ops,
                    &extra,
                    timeline.frame_start,
                    weights,
                    out,
                )?;
                clips.push(clip);
                extra.extend(shapes);
            }
            Motion::Ik {
                clip,
                base,
                child,
                plane,
                tip,
                bend,
                targets,
            } => {
                let a = clips
                    .iter_mut()
                    .find(|a| &a.name == clip)
                    .ok_or("unknown ik clip")?;
                if targets[0][0] != timeline.frame_start {
                    return Err("ik targets must start at frame_start".into());
                }
                if a.curves.iter().any(|c| {
                    (&c.target == child && c.path != AnimPath::RotationEuler)
                        || (&c.target == base && c.path == AnimPath::Scale)
                }) {
                    return Err("ik requires constant bone lengths".into());
                }
                let keys = solve(offset(base, child)?, *tip, plane, *bend, targets)?;
                for (target, keys) in [base, child].into_iter().zip(keys) {
                    a.curves
                        .retain(|c| &c.target != target || c.path != AnimPath::RotationEuler);
                    a.curves.push(FCurve {
                        target: target.clone(),
                        path: AnimPath::RotationEuler,
                        keys,
                    });
                }
            }
            Motion::Limit {
                clip,
                target,
                path,
                axis,
                min,
                max,
            } => {
                let a = clips
                    .iter_mut()
                    .find(|a| &a.name == clip)
                    .ok_or("unknown limit clip")?;
                let curve = a
                    .curves
                    .iter_mut()
                    .find(|c| &c.target == target && c.path == *path)
                    .ok_or("missing limit track")?;
                let first = curve.keys[0].frame;
                let end = curve.keys[curve.keys.len() - 1].frame;
                if first.fract() != 0. || end.fract() != 0. || end - first > 10000. {
                    return Err("limit requires bounded integer frame range".into());
                }
                curve.keys = (0..=(end - first) as usize)
                    .map(|i| {
                        let f = first + i as f64;
                        let mut v = eval_curve(&curve.keys, f);
                        v[*axis] = v[*axis].clamp(*min, *max);
                        key(f, v)
                    })
                    .collect();
            }
        }
    }
    Ok((clips, extra))
}
