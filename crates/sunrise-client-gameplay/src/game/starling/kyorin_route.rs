//! A wall-clock script, independent of the number of frames drawn.
use sunrise_client::benchmark::SCENES;

// Every edited chunk and spawned entity is beyond even the 1024-chunk far terrain
// radius of every control flight, including in the case of a reused LOD cache.
const ARENA_X: i32 = 32768;

pub fn camera(ms: u32) -> ([f64; 3], f32, f32) {
    if !(60_000..240_000).contains(&ms) {
        let t = ms % 60_000;
        let (_, from, to, pitch) = SCENES[[3, 1, 2, 0][(t / 15_000) as usize]];
        let delta: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
        let at = std::array::from_fn(|i| from[i] + delta[i] * f64::from(t % 15_000) / 15_000.);
        return (
            at,
            (-delta[0]).atan2(delta[2]).to_degrees() as f32,
            pitch as f32,
        );
    }
    let phase = f64::from(ms % 60_000) * std::f64::consts::TAU / 30_000.;
    let (x, z) = phase.sin_cos();
    if ms >= 180_000 {
        return (
            [
                f64::from(ARENA_X) + x * 9.,
                215. + (phase * 2.).sin() * 3.,
                184. + z * 9.,
            ],
            (-x).atan2(z).to_degrees() as f32 + 180.,
            14.,
        );
    }
    let (cx, y, r) = if ms < 120_000 {
        (8., 162., 18.)
    } else {
        (72., 159., 15.)
    };
    (
        [f64::from(ARENA_X) + cx + x * r, y + 60., 8. + z * r],
        x.atan2(-z).to_degrees() as f32,
        32.,
    )
}

// Single-player console events. Never dispatch more than one batch per frame.
pub const EVENTS: [u32; 20] = [
    0, 65_000, 66_000, 76_000, 86_000, 96_000, 106_000, 125_000, 126_000, 127_000, 128_000,
    129_000, 130_000, 131_000, 132_000, 133_000, 180_000, 185_000, 186_000, 233_000,
];
pub fn commands(event: usize) -> Vec<String> {
    match event {
        0 => [
            "gamerule advance_time false",
            "gamerule advance_weather false",
            "weather clear",
            "time set noon",
        ]
        .map(String::from)
        .to_vec(),
        1 => vec!["fill 32767 207 -1 32785 207 17 minecraft:obsidian".into()],
        2..=6 => {
            let mut list = vec!["fill 32770 208 2 32782 210 14 minecraft:sandstone".into()];
            for x in [4, 8, 12] {
                let x = ARENA_X + x;
                for z in [4, 8, 12] {
                    list.push(format!("summon minecraft:tnt {x} 211 {z}"));
                }
            }
            list
        }
        7 => vec![
            "fill 32829 209 -3 32851 209 19 minecraft:stone".into(),
            "fill 32829 210 -3 32829 212 19 minecraft:glass".into(),
            "fill 32851 210 -3 32851 212 19 minecraft:glass".into(),
            "fill 32830 210 -3 32850 212 -3 minecraft:glass".into(),
            "fill 32830 210 19 32850 212 19 minecraft:glass".into(),
        ],
        8..=15 => (0..8)
            .map(|i| {
                format!(
                    "summon minecraft:{} {} 210 {}",
                    ["cow", "sheep", "pig", "chicken"][(i + event) % 4],
                    ARENA_X as usize + 65 + i * 2,
                    1 + (event - 8) * 2
                )
            })
            .collect(),
        16 => vec!["weather rain".into()],
        17 => vec![
            "give @s minecraft:torch 1".into(),
            "fill 32755 203 171 32781 203 197 minecraft:grass_block".into(),
            "fill 32764 207 180 32772 211 188 minecraft:oak_leaves[persistent=true]".into(),
            "fill 32756 205 172 32780 208 196 minecraft:oak_leaves[persistent=true]".into(),
            "fill 32756 222 172 32780 223 178 minecraft:oak_leaves[persistent=true]".into(),
            "fill 32756 222 190 32780 223 196 minecraft:oak_leaves[persistent=true]".into(),
            "fill 32766 212 182 32770 212 186 minecraft:glowstone".into(),
        ],
        18 => vec!["fill 32766 213 182 32770 213 186 minecraft:water".into()],
        19 => vec!["weather clear".into(), "clear @s minecraft:torch".into()],
        _ => Vec::new(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warm_matches_cold() {
        assert_eq!(camera(300_000), camera(0));
        for t in (0..45_000).step_by(17) {
            assert_eq!(camera(t), camera(t + 240_000));
        }
    }
    #[test]
    fn schedule_is_bounded() {
        assert!(EVENTS.windows(2).all(|t| t[0] < t[1]));
        let all: Vec<_> = (0..EVENTS.len()).flat_map(commands).collect();
        assert_eq!(all.iter().filter(|s| s.starts_with("summon ")).count(), 109);
        assert!(all.len() < 144);
    }
    #[test]
    fn modified_scenes_are_outside_control_lod() {
        let far_edge = SCENES
            .iter()
            .map(|(_, a, b, _)| a[0].max(b[0]) as i32)
            .max()
            .unwrap()
            + 1024 * 16;
        for t in (60_000..240_000).step_by(17) {
            assert!(camera(t).0[0] > f64::from(far_edge));
        }
        for cmd in (0..EVENTS.len()).flat_map(commands) {
            let words: Vec<_> = cmd.split_whitespace().collect();
            let indices: &[usize] = match words[0] {
                "fill" => &[1, 4],
                "summon" => &[2],
                _ => continue,
            };
            for &i in indices {
                assert!(words[i].parse::<i32>().unwrap() > far_edge, "{cmd}");
            }
        }
    }
}
