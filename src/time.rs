//! Time control: how long to think about one move.

use std::time::Duration;

/// Moves the remaining time should last for, if the clock does not say.
const EXPECTED_MOVES: u32 = 30;
/// Kept aside for the time a move takes to reach the other program.
const OVERHEAD: Duration = Duration::from_millis(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// After this, do not start searching one step deeper.
    pub soft: Duration,
    /// After this, stop at once.
    pub hard: Duration,
}

impl Budget {
    /// For a clock with `remaining` time, `increment` per move and, if known,
    /// the number of moves until more time is added.
    pub fn from_clock(
        remaining: Duration,
        increment: Duration,
        moves_to_go: Option<u32>,
    ) -> Budget {
        let available = remaining.saturating_sub(OVERHEAD);
        let moves = moves_to_go
            .unwrap_or(EXPECTED_MOVES)
            .clamp(1, EXPECTED_MOVES);
        let target = available / moves + increment * 3 / 4;
        // Never risk the whole clock, not even on the last move before more
        // time arrives.
        let limit = if moves == 1 {
            available * 9 / 10
        } else {
            available / 2
        };
        let hard = (target * 3).min(limit);
        Budget {
            // The next step usually takes several times longer than all the
            // previous ones, so it is rarely worth starting late.
            soft: (target / 2).min(hard),
            hard,
        }
    }

    /// For a fixed time per move.
    pub fn exactly(time: Duration) -> Budget {
        let time = time.saturating_sub(OVERHEAD);
        Budget {
            soft: time,
            hard: time,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn never_plans_to_use_the_whole_clock() {
        for remaining in [0, 5, 20, 100, 1_000, 60_000, 900_000] {
            for increment in [0, 50, 5_000] {
                for moves_to_go in [None, Some(0), Some(1), Some(2), Some(40)] {
                    let budget = Budget::from_clock(ms(remaining), ms(increment), moves_to_go);
                    assert!(budget.soft <= budget.hard);
                    assert!(
                        budget.hard <= ms(remaining).saturating_sub(OVERHEAD),
                        "{remaining} {increment} {moves_to_go:?}: {budget:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn spends_more_with_more_time() {
        let short = Budget::from_clock(ms(10_000), ms(0), None);
        let long = Budget::from_clock(ms(60_000), ms(0), None);
        let with_increment = Budget::from_clock(ms(10_000), ms(1_000), None);
        assert!(short.soft < long.soft && short.soft < with_increment.soft);
    }
}
