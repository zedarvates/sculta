//! An opt-in recipe. Nodes reference earlier bindings only. Reuse the normal
//! evaluator and its single outer transaction, including strict rollback.
use super::{run_tokens, tokenize, Scene, Tok};
use crate::LangError::{self, Message};
use std::collections::{BTreeMap, BTreeSet};
type Token = (Tok, usize);
type Params = BTreeMap<String, f64>;
fn rows(t: &[Token]) -> Vec<&[Token]> {
    t.split(|x| matches!(x.0, Tok::Newline | Tok::Eof))
        .filter(|x| !x.is_empty())
        .collect()
}
fn params(t: &[Token]) -> Result<Params, LangError> {
    let [_, (Tok::LParen, _), body @ .., (Tok::RParen, _)] = t else {
        return Err(Message("expected named parameters".into()));
    };
    let mut p = Params::new();
    for arg in body.split(|t| t.0 == Tok::Comma) {
        let [(Tok::Ident(name), _), (Tok::Eq, _), value @ ..] = arg else {
            return Err(Message("expected parameter=value".into()));
        };
        let x = match value {
            [(Tok::Num(n), _)] => *n,
            [(Tok::Minus, _), (Tok::Num(n), _)] => -*n,
            _ => return Err(Message("parameter requires a numeric literal".into())),
        };
        if !x.is_finite() || name.starts_with('_') || p.insert(name.clone(), x).is_some() {
            return Err(Message(format!("invalid or duplicate parameter {name}")));
        }
    }
    Ok(p)
}
fn call(t: &[Token], name: &str) -> bool {
    matches!(t,[(Tok::Ident(k),_),(Tok::LParen,_),..] if k==name)
}
pub(super) fn dispatch(scene: &mut Scene, src: &str, t: Vec<Token>) -> Result<(), LangError> {
    let input = rows(&t);
    let Some(&first) = input.first() else {
        return Ok(());
    };
    let saved = scene.reactive_source();
    let initial = saved.is_none();
    if initial && !call(first, "reactive") {
        return run_tokens(scene, t);
    }
    if initial
        && (!scene.part_names().is_empty()
            || !scene.scalars().is_empty()
            || scene.total_instance_count() != 0)
    {
        return Err(Message("reactive requires an empty scene".into()));
    }
    let inspect = call(first, "graph") && first.len() == 3 && first[2].0 == Tok::RParen;
    if !initial && (input.len() != 1 || !(inspect || call(first, "update"))) {
        return Err(Message(
            "use update(name=value), graph() or reset the reactive scene".into(),
        ));
    }
    let original;
    let recipe = if let Some(source) = saved {
        original = tokenize(&source).map_err(Message)?;
        rows(&original)
    } else {
        input
    };
    let defaults = params(recipe[0])?;
    let changes = if initial {
        defaults.clone()
    } else if inspect {
        Params::new()
    } else {
        params(first)?
    };
    if recipe.len() > 4096 || recipe.len() < 2 {
        return Err(Message("expected 1..4095 recipe nodes".into()));
    }
    let mut dirty = BTreeSet::new();
    for (k, v) in changes {
        if !defaults.contains_key(&k) {
            return Err(Message(format!("unknown parameter {k}")));
        }
        if scene.get_scalar(&k) != Some(v) {
            scene.set_scalar(&k, v);
            dirty.insert(k);
        }
    }
    let mut names: BTreeSet<_> = defaults.keys().cloned().collect();
    let mut nodes = Vec::new();
    for (i, &stmt) in recipe.iter().enumerate().skip(1) {
        let (name, start, helper) = match stmt {
            [(Tok::Ident(d), _), (Tok::Ident(n), _), ..] if d == "def" => (n.clone(), 2, true),
            [(Tok::Ident(n), _), (Tok::Eq, _), ..] => (n.clone(), 2, n.starts_with('_')),
            _ if call(stmt, "inst") || call(stmt, "instance") => {
                let label = stmt
                    .windows(3)
                    .find_map(|s| match s {
                        [(Tok::Ident(k), _), (Tok::Eq, _), (Tok::Str(n), _)] if k == "name" => {
                            Some(n.clone())
                        }
                        _ => None,
                    })
                    .ok_or_else(|| Message("reactive inst requires a literal name".into()))?;
                (format!("@{label}"), 0, false)
            }
            _ if call(stmt, "clearance") || call(stmt, "section") => (format!("?{i}"), 0, false),
            _ => {
                return Err(Message(format!(
                    "line {}: unsupported reactive statement",
                    stmt[0].1
                )))
            }
        };
        if !names.insert(name.clone()) {
            return Err(Message(format!("duplicate binding {name}")));
        }
        nodes.push((name, start, helper, stmt));
    }
    let mut known: BTreeSet<_> = defaults.keys().cloned().collect();
    let mut plan = Vec::new();
    for (name, start, helper, stmt) in nodes {
        let mut deps = BTreeSet::new();
        for j in start..stmt.len() {
            let (Tok::Ident(id), _) = &stmt[j] else {
                continue;
            };
            if matches!(stmt.get(j + 1), Some((Tok::Eq, _))) {
                continue;
            }
            if matches!(stmt.get(j + 1), Some((Tok::LParen, _)))
                && matches!(
                    id.as_str(),
                    "undo"
                        | "rollback"
                        | "checkpoint"
                        | "del"
                        | "units"
                        | "load_scene"
                        | "import"
                        | "load"
                        | "action"
                        | "scene"
                        | "keyframe"
                        | "fcurve"
                        | "armature"
                        | "skin"
                        | "shape_key"
                        | "vertex_group"
                        | "morph_curve"
                        | "ik"
                        | "nla"
                        | "limit"
                        | "inst"
                        | "instance"
                        | "group"
                        | "save"
                        | "export"
                )
                && !(j == 0 && name.starts_with('@'))
            {
                return Err(Message(format!("unsupported side effect {id} in recipe")));
            }
            if names.contains(id) {
                if !known.contains(id) {
                    return Err(Message(format!(
                        "cycle or forward reference {name} -> {id}"
                    )));
                }
                deps.insert(id.clone());
            }
        }
        known.insert(name.clone());
        if initial || !dirty.is_disjoint(&deps) {
            dirty.insert(name.clone());
        }
        if inspect {
            scene.push_note(format!(
                "{name} <- {}",
                deps.iter().cloned().collect::<Vec<_>>().join(",")
            ));
        }
        plan.push((name, helper, stmt, deps));
    }
    if inspect {
        return Ok(());
    }
    let mut need = dirty;
    // Local meshes, macro definitions and lists live only in Parser::vars.
    let mut selected = Vec::new();
    for (name, helper, stmt, deps) in plan.into_iter().rev() {
        if !need.contains(&name) {
            continue;
        }
        for dep in deps {
            if scene.get_scalar(&dep).is_none() && scene.get_part(&dep).is_err() {
                need.insert(dep);
            }
        }
        selected.push((name, helper, stmt));
    }
    let mut code = Vec::new();
    let mut rebuilt = Vec::new();
    for (name, helper, stmt) in selected.into_iter().rev() {
        if !helper {
            rebuilt.push(name);
        }
        code.extend_from_slice(stmt);
        code.push((Tok::Newline, stmt[0].1));
    }
    code.push((Tok::Eof, 1));
    run_tokens(scene, code)?;
    if initial {
        scene.set_reactive_source(src.into());
    }
    scene.push_note(format!(
        "recomputed={} [{}]",
        rebuilt.len(),
        rebuilt.join(",")
    ));
    Ok(())
}
