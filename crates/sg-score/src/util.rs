/// MIDI pitch of scale degree `deg` above `root` (octaves repeat the scale), capped at 127.
pub fn degree_midi(root: u8, scale: &[u8], deg: usize) -> u8 {
    let n = scale.len().max(1);
    let step = scale.get(deg % n).copied().unwrap_or(0) as u32; // Saturating: any octave past the tenth is above MIDI 127 anyway.
    let oct = (deg / n).min(11) as u32;
    (root as u32 + 12 * oct + step).min(127) as u8
}

/// Ranks by a key: `rank[i]` is item i's place in ascending order (ties keep input order).
pub fn ranks(keys: &[f64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by(|a, b| keys[*a].total_cmp(&keys[*b]));
    let mut r = vec![0; keys.len()];
    for (k, i) in order.into_iter().enumerate() {
        r[i] = k;
    }
    r
}
