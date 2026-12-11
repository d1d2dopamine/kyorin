//! Plan one complete pickup/place/return transaction. Predict the result before
//! clicking so a refused move or a server correction cancels the next step.

pub fn step<T>(
    slots: &mut [Option<T>],
    capacity: impl Fn(&T) -> u32,
    compatible: impl Fn(&T, &T) -> bool,
    before: impl Fn(&T, &T) -> bool,
    count: impl Fn(&mut T) -> &mut u32,
) -> Option<(usize, usize)> {
    for to in 0..slots.len() {
        let (left, right) = slots.split_at_mut(to + 1);
        let Some(dst) = &mut left[to] else { continue };
        let room = capacity(dst).saturating_sub(*count(dst));
        if room == 0 {
            continue;
        }
        for (offset, source) in right.iter_mut().enumerate() {
            let Some(src) = source else { continue };
            if !compatible(dst, src) {
                continue;
            }
            let moved = room.min(*count(src));
            *count(dst) += moved;
            *count(src) -= moved;
            if *count(src) == 0 {
                *source = None;
            }
            return Some((to + 1 + offset, to));
        }
    }
    for to in 0..slots.len() {
        let mut best = to;
        for from in to + 1..slots.len() {
            if let Some(src) = &slots[from]
                && slots[best].as_ref().is_none_or(|dst| before(src, dst))
            {
                best = from;
            }
        }
        if best != to {
            slots.swap(best, to);
            return Some((best, to));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    type Stack = (char, u32, u32);
    fn plan(slots: &mut [Option<Stack>]) -> Option<(usize, usize)> {
        step(
            slots,
            |_| 16,
            |a, b| a.0 == b.0 && a.2 == b.2,
            |a, b| a.0 < b.0 || (a.0 == b.0 && a.1 > b.1),
            |s| &mut s.1,
        )
    }

    #[test]
    fn merge_respects_capacity_metadata_and_conservation() {
        let mut slots = [Some(('b', 12, 0)), Some(('b', 2, 1)), Some(('b', 9, 0))];
        assert_eq!(plan(&mut slots), Some((2, 0)));
        assert_eq!(
            slots,
            [Some(('b', 16, 0)), Some(('b', 2, 1)), Some(('b', 5, 0))]
        );
        assert_eq!(plan(&mut slots), Some((2, 1)));
        assert_eq!(plan(&mut slots), None);
    }

    #[test]
    fn compacts_and_stops_without_touching_unrelated_slots() {
        let mut slots = [
            Some(('z', 1, 0)),
            None,
            Some(('b', 2, 0)),
            Some(('a', 1, 0)),
            Some(('b', 5, 0)),
        ];
        let mut steps = 0;
        while plan(&mut slots[1..]).is_some() {
            steps += 1;
            assert!(steps <= 4);
        }
        assert_eq!(
            slots,
            [
                Some(('z', 1, 0)),
                Some(('a', 1, 0)),
                Some(('b', 7, 0)),
                None,
                None
            ]
        );
        assert_eq!(plan(&mut []), None);
    }
}
