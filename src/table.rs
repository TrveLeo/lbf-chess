//! Transposition table: remembers positions already searched, which often
//! come up again through a different order of moves.

use crate::search::MATE_RANGE;
use crate::types::Move;

/// What a stored score says about the true one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Exact,
    /// The true score is at least this.
    Lower,
    /// The true score is at most this.
    Upper,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Half-moves searched below the position.
    pub depth: u8,
    pub bound: Bound,
    pub score: i32,
    pub best: Option<Move>,
}

#[derive(Clone, Copy)]
struct Slot {
    hash: u64,
    score: i16,
    depth: u8,
    bound: Bound,
    best: Option<Move>,
}

const EMPTY: Slot = Slot {
    hash: 0,
    score: 0,
    // Real entries always have a depth.
    depth: 0,
    bound: Bound::Exact,
    best: None,
};

pub struct Table {
    /// Empty, or as many as a power of two.
    slots: Vec<Slot>,
}

impl Table {
    /// Uses at most `megabytes`. With 0 the table remembers nothing.
    pub fn new(megabytes: usize) -> Table {
        let fitting = megabytes * 1024 * 1024 / size_of::<Slot>();
        let count = if fitting == 0 {
            0
        } else {
            1 << fitting.ilog2()
        };
        Table {
            slots: vec![EMPTY; count],
        }
    }

    pub fn clear(&mut self) {
        self.slots.fill(EMPTY);
    }

    /// `ply` is the distance from the root to the position.
    pub fn get(&self, hash: u64, ply: u32) -> Option<Entry> {
        let slot = self.slots.get(self.index(hash)?)?;
        (slot.hash == hash && slot.depth > 0).then(|| Entry {
            depth: slot.depth,
            bound: slot.bound,
            score: from_position(slot.score.into(), ply),
            best: slot.best,
        })
    }

    /// Remembers an entry, replacing whatever shares its slot. If `entry` has
    /// no best move, one already known for the same position is kept.
    pub fn put(&mut self, hash: u64, ply: u32, entry: Entry) {
        let Some(index) = self.index(hash) else {
            return;
        };
        let slot = &mut self.slots[index];
        let known = if slot.hash == hash { slot.best } else { None };
        *slot = Slot {
            hash,
            score: to_position(entry.score, ply) as i16,
            depth: entry.depth,
            bound: entry.bound,
            best: entry.best.or(known),
        };
    }

    fn index(&self, hash: u64) -> Option<usize> {
        let last = self.slots.len().checked_sub(1)?;
        Some(hash as usize & last)
    }
}

/// Mate scores count from the root, but the same position can be at another
/// distance next time, so they are stored counting from the position.
fn to_position(score: i32, ply: u32) -> i32 {
    if score >= MATE_RANGE {
        score + ply as i32
    } else if score <= -MATE_RANGE {
        score - ply as i32
    } else {
        score
    }
}

fn from_position(score: i32, ply: u32) -> i32 {
    if score >= MATE_RANGE {
        score - ply as i32
    } else if score <= -MATE_RANGE {
        score + ply as i32
    } else {
        score
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::MATE;

    fn entry(score: i32, best: Option<Move>) -> Entry {
        Entry {
            depth: 3,
            bound: Bound::Exact,
            score,
            best,
        }
    }

    #[test]
    fn remembers_entries_by_full_hash() {
        let mut table = Table::new(1);
        let same_slot = 7 | 1 << 60;
        assert_eq!(table.get(7, 0), None);
        table.put(7, 0, entry(-35, None));
        assert_eq!(table.get(7, 0), Some(entry(-35, None)));
        assert_eq!(table.get(same_slot, 0), None);
        table.put(same_slot, 0, entry(12, None));
        assert_eq!(table.get(7, 0), None);
        table.clear();
        assert_eq!(table.get(same_slot, 0), None);
    }

    #[test]
    fn keeps_a_known_best_move() {
        let mut table = Table::new(1);
        let mv = crate::position::Position::start().find_move("e2e4");
        table.put(7, 0, entry(1, mv));
        table.put(7, 0, entry(2, None));
        assert_eq!(table.get(7, 0), Some(entry(2, mv)));
    }

    #[test]
    fn mate_distance_follows_the_position() {
        let mut table = Table::new(1);
        // Mate 5 half-moves from the root, seen at ply 3: 2 from the position.
        for sign in [1, -1] {
            table.put(7, 3, entry(sign * (MATE - 5), None));
            assert_eq!(table.get(7, 1).unwrap().score, sign * (MATE - 3));
        }
    }

    #[test]
    fn size_zero_remembers_nothing() {
        let mut table = Table::new(0);
        table.put(7, 0, entry(1, None));
        assert_eq!(table.get(7, 0), None);
        assert_eq!(size_of::<Slot>(), 16);
    }
}
