use std::collections::{HashMap, HashSet};

use crate::BrickColor;

/// One resulting cluster after reducing colors by perceptual CIELAB similarity.
#[derive(Debug, Clone)]
pub struct MergedColorGroup {
    pub representative: BrickColor,
    /// `(original_color, piece_count)` for every source color mapped into this group.
    pub members: Vec<(BrickColor, u32)>,
    pub total_qty: u32,
    pub max_delta_e: f32,
}

/// Non-destructive color reduction result mapping original color IDs to their reduced targets.
#[derive(Debug, Clone, Default)]
pub struct ColorRemapResult {
    pub remap: HashMap<i32, BrickColor>,
    pub groups: Vec<MergedColorGroup>,
}

/// Converts a 0..1 sRGB triplet into perceptual CIELAB `(L*, a*, b*)` (D65 illuminant).
pub fn srgb_to_lab(rgb: [f32; 3]) -> [f32; 3] {
    let lin = |c: f32| -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let r = lin(rgb[0]);
    let g = lin(rgb[1]);
    let b = lin(rgb[2]);

    // sRGB -> XYZ (D65)
    let x = (r * 0.4124564 + g * 0.3575761 + b * 0.1804375) / 0.95047;
    let y = r * 0.2126729 + g * 0.7151522 + b * 0.0721750;
    let z = (r * 0.0193339 + g * 0.1191920 + b * 0.9503041) / 1.08883;

    let f = |t: f32| -> f32 {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);

    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Perceptual CIELAB ΔE (Euclidean Lab distance) between two `BrickColor`s.
pub fn color_delta_e(a: &BrickColor, b: &BrickColor) -> f32 {
    let la = srgb_to_lab(a.rgb_f32());
    let lb = srgb_to_lab(b.rgb_f32());
    let dl = la[0] - lb[0];
    let da = la[1] - lb[1];
    let db = la[2] - lb[2];
    (dl * dl + da * da + db * db).sqrt()
}

/// Reduces a set of `(BrickColor, piece_count)` entries down to at most `target_count`
/// colors by iteratively merging the closest perceptual CIELAB pair.
///
/// Any color ID in `locked_color_ids` is pinned and will never be merged into another
/// color (though unlocked neighbors may still merge into a locked color).
pub fn reduce_colors_by_similarity(
    colors: &[(BrickColor, u32)],
    target_count: usize,
    locked_color_ids: &HashSet<i32>,
) -> ColorRemapResult {
    if colors.is_empty() {
        return ColorRemapResult::default();
    }

    struct Cluster {
        rep: BrickColor,
        rep_lab: [f32; 3],
        locked: bool,
        members: Vec<(BrickColor, u32)>,
        total_qty: u32,
        max_delta_e: f32,
    }

    // Deduplicate by color.id while summing quantities
    let mut by_id: HashMap<i32, (BrickColor, u32)> = HashMap::new();
    for (c, qty) in colors {
        by_id
            .entry(c.id)
            .and_modify(|e| e.1 = e.1.saturating_add(*qty))
            .or_insert_with(|| (c.clone(), *qty));
    }

    let mut clusters: Vec<Cluster> = by_id
        .into_values()
        .map(|(c, qty)| {
            let lab = srgb_to_lab(c.rgb_f32());
            let locked = locked_color_ids.contains(&c.id);
            Cluster {
                rep_lab: lab,
                rep: c.clone(),
                locked,
                members: vec![(c, qty)],
                total_qty: qty,
                max_delta_e: 0.0,
            }
        })
        .collect();

    // Deterministic ordering: highest quantity first, then color id
    clusters.sort_by(|a, b| b.total_qty.cmp(&a.total_qty).then_with(|| a.rep.id.cmp(&b.rep.id)));

    let locked_count = clusters.iter().filter(|c| c.locked).count();
    let effective_target = target_count.max(locked_count).max(1);

    while clusters.len() > effective_target {
        let mut best_pair: Option<(usize, usize, f32)> = None;

        for i in 0..clusters.len() {
            for j in (i + 1)..clusters.len() {
                if clusters[i].locked && clusters[j].locked {
                    continue;
                }
                let dl = clusters[i].rep_lab[0] - clusters[j].rep_lab[0];
                let da = clusters[i].rep_lab[1] - clusters[j].rep_lab[1];
                let db = clusters[i].rep_lab[2] - clusters[j].rep_lab[2];
                let dist = (dl * dl + da * da + db * db).sqrt();
                if best_pair.map(|(_, _, d)| dist < d).unwrap_or(true) {
                    best_pair = Some((i, j, dist));
                }
            }
        }

        let Some((i, j, dist)) = best_pair else {
            break;
        };

        // Decide survivor: locked beats unlocked; otherwise higher piece count wins
        let keep_i = if clusters[i].locked != clusters[j].locked {
            clusters[i].locked
        } else {
            clusters[i].total_qty >= clusters[j].total_qty
        };

        let (dst_idx, src_idx) = if keep_i { (i, j) } else { (j, i) };
        let src = clusters.remove(src_idx);
        let adj_dst = if src_idx < dst_idx { dst_idx - 1 } else { dst_idx };
        let dst = &mut clusters[adj_dst];

        dst.total_qty = dst.total_qty.saturating_add(src.total_qty);
        dst.max_delta_e = dst.max_delta_e.max(src.max_delta_e).max(dist);
        for (mc, mq) in src.members {
            let member_de = color_delta_e(&dst.rep, &mc);
            dst.max_delta_e = dst.max_delta_e.max(member_de);
            dst.members.push((mc, mq));
        }
    }

    clusters.sort_by(|a, b| b.total_qty.cmp(&a.total_qty).then_with(|| a.rep.id.cmp(&b.rep.id)));

    let mut remap = HashMap::new();
    let mut groups = Vec::with_capacity(clusters.len());
    for mut cl in clusters {
        cl.members.sort_by(|a, b| b.1.cmp(&a.1));
        for (mc, _) in &cl.members {
            remap.insert(mc.id, cl.rep.clone());
        }
        groups.push(MergedColorGroup {
            representative: cl.rep,
            members: cl.members,
            total_qty: cl.total_qty,
            max_delta_e: cl.max_delta_e,
        });
    }

    ColorRemapResult { remap, groups }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: i32, name: &str, rgb: &str) -> BrickColor {
        BrickColor {
            id,
            name: name.to_string(),
            rgb: rgb.to_string(),
            is_trans: false,
        }
    }

    #[test]
    fn merges_similar_shades_first_and_respects_locked_colors() {
        let colors = vec![
            (mk(4, "Red", "C91A09"), 100),
            (mk(320, "Dark Red", "720E0F"), 20),
            (mk(1, "Blue", "0055BF"), 80),
            (mk(212, "Bright Light Blue", "9FC3E9"), 15),
            (mk(14, "Yellow", "F2CD37"), 60),
        ];

        // Reduce 5 -> 3: Dark Red merges into Red, Bright Light Blue merges into Blue
        let res = reduce_colors_by_similarity(&colors, 3, &HashSet::new());
        assert_eq!(res.groups.len(), 3);
        assert_eq!(res.remap[&320].id, 4);
        assert_eq!(res.remap[&212].id, 1);
        assert_eq!(res.remap[&14].id, 14);

        // Lock Dark Red (320) -> Dark Red must survive as its own group
        let mut locked = HashSet::new();
        locked.insert(320);
        let res_locked = reduce_colors_by_similarity(&colors, 3, &locked);
        assert_eq!(res_locked.groups.len(), 3);
        assert!(res_locked.groups.iter().any(|g| g.representative.id == 320));
    }
}
