use super::{
    add, arg, axis, center, encoded_size, index, scale, sub, Edit, Result, Value, MAX_BYTES, V,
};
use crate::model::{parse_color, Surface};

pub(super) fn finish(edit: &mut Edit, op: &str, a: &Value) -> Result<()> {
    let transfer = op == "scene_transfer_finish";
    let (material, color) = if transfer {
        let p = &edit.scene.parts[index(&edit.scene, arg(a, "reference")?)?];
        (p.material.clone(), p.color.clone())
    } else {
        let color = a.get("color").map(|_| arg(a, "color")).transpose()?;
        parse_color(color.as_deref())?;
        (Some(arg::<Surface>(a, "material")?), color)
    };
    if encoded_size(&material)? * edit.selected.len() > MAX_BYTES {
        return Err("material copies exceed load request byte limit".into());
    }
    for &i in &edit.selected {
        let p = &mut edit.scene.parts[i];
        p.material.clone_from(&material);
        if transfer || color.is_some() {
            p.color.clone_from(&color);
        }
    }
    Ok(())
}

pub(super) fn gradient(edit: &mut Edit, a: &Value) -> Result<()> {
    fn rgb(hex: &str) -> Result<V> {
        parse_color(Some(hex))?;
        let byte = |i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as f64;
        Ok([byte(1), byte(3), byte(5)])
    }
    let from = rgb(arg(a, "from")?)?;
    let to = rgb(arg(a, "to")?)?;
    let k = axis(a)?;
    let position = |i: usize| center(edit.bounds[i])[k];
    let (low, high) = edit
        .selected
        .iter()
        .map(|&i| position(i))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
    if low == high {
        return Err("gradient needs distinct centre coordinates".into());
    }
    for &i in &edit.selected {
        let fraction = (position(i) - low) / (high - low);
        let [r, g, b] = add(from, scale(sub(to, from), fraction)).map(|x| x.round() as u8);
        edit.scene.parts[i].color = Some(format!("#{r:02X}{g:02X}{b:02X}"));
    }
    Ok(())
}
