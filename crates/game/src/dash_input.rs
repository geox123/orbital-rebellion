//! Keep a short dash chord intact between keyboard events and the next fixed step.
use std::collections::HashSet;
use winit::keyboard::KeyCode::{self, *};

pub(super) fn is_drive_key(code: KeyCode) -> bool {
    matches!(
        code,
        ShiftLeft
            | ShiftRight
            | KeyW
            | KeyS
            | KeyA
            | KeyD
            | Space
            | ControlLeft
            | ControlRight
            | KeyC
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Axes {
    pub forward: f32,
    pub right: f32,
    pub up: bool,
    pub down: bool,
}

impl Axes {
    fn held(keys: &HashSet<KeyCode>) -> Self {
        let key = |code| f32::from(keys.contains(&code));
        Self {
            forward: key(KeyW) - key(KeyS),
            right: key(KeyD) - key(KeyA),
            up: keys.contains(&Space),
            down: [ControlLeft, ControlRight, KeyC]
                .iter()
                .any(|k| keys.contains(k)),
        }
    }
}

#[derive(Default)]
pub(super) struct Queue(Option<(u32, Axes)>);

impl Queue {
    pub fn press(&mut self, frame: u32, code: KeyCode, held: &HashSet<KeyCode>) {
        if matches!(code, ShiftLeft | ShiftRight) {
            self.0 = Some((frame, Axes::held(held)));
        } else if let Some((id, axes)) = &mut self.0
            && *id == frame
        {
            // Shift can arrive first. Complete the chord without reversing a
            // direction that was already held when the Pilot pressed Shift.
            match code {
                KeyW | KeyS if axes.forward == 0. => {
                    axes.forward = if code == KeyW { 1. } else { -1. };
                }
                KeyA | KeyD if axes.right == 0. => {
                    axes.right = if code == KeyD { 1. } else { -1. };
                }
                Space | ControlLeft | ControlRight | KeyC if !axes.up && !axes.down => {
                    axes.up = code == Space;
                    axes.down = !axes.up;
                }
                _ => {}
            }
        }
    }

    pub fn sample(
        &self,
        keys: &HashSet<KeyCode>,
        frame: Option<u32>,
        airborne: bool,
    ) -> (Axes, bool) {
        let live = Axes::held(keys);
        let Some((id, mut launch)) = self.0 else {
            return (live, false);
        };
        if frame != Some(id) {
            return (live, false);
        }
        if !airborne {
            // Ground hops and shield holds still use live input.
            launch.up = live.up;
            launch.down = live.down;
        }
        (launch, true)
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releasing_all_keys_before_the_tick_preserves_a_sideways_dive() {
        for down in [KeyC, ControlLeft, ControlRight] {
            let mut queue = Queue::default();
            queue.press(4, ShiftLeft, &HashSet::from([KeyA, down]));
            let (axes, pressed) = queue.sample(&HashSet::new(), Some(4), true);
            assert!(pressed && axes.right == -1. && axes.down && !axes.up);
        }
    }

    #[test]
    fn shift_first_accepts_quick_diagonals_then_hands_steering_back_to_held_keys() {
        let mut queue = Queue::default();
        let mut keys = HashSet::new();
        for code in [ShiftRight, KeyS, Space, KeyD] {
            queue.press(7, code, &keys);
            keys.insert(code);
        }
        keys = HashSet::from([ShiftRight, KeyA]);
        queue.press(7, KeyA, &keys);
        let (axes, pressed) = queue.sample(&keys, Some(7), true);
        assert!(pressed && axes.forward == -1. && axes.right == 1. && axes.up);
        queue.clear();
        let (axes, pressed) = queue.sample(&keys, Some(7), true);
        assert!(!pressed && axes.forward == 0. && axes.right == -1. && !axes.up);
    }

    #[test]
    fn a_ground_tap_keeps_the_direction_without_raising_a_released_shield() {
        let mut queue = Queue::default();
        queue.press(2, ShiftLeft, &HashSet::from([KeyW, KeyA, ControlLeft]));
        let (axes, pressed) = queue.sample(&HashSet::new(), Some(2), false);
        assert!(pressed && axes.forward == 1. && axes.right == -1. && !axes.down);
    }

    #[test]
    fn a_neutral_shift_uses_aim_and_a_later_shift_can_replace_it() {
        let mut queue = Queue::default();
        queue.press(8, ShiftLeft, &HashSet::new());
        assert_eq!(
            queue.sample(&HashSet::new(), Some(8), true),
            (Axes::default(), true)
        );
        queue.press(8, ShiftRight, &HashSet::from([Space]));
        queue.press(8, KeyC, &HashSet::new());
        let (axes, pressed) = queue.sample(&HashSet::new(), Some(8), true);
        assert!(pressed && axes.up && !axes.down);
    }

    #[test]
    fn cancelled_or_unrelated_inputs_cannot_launch_the_queued_dash() {
        let mut queue = Queue::default();
        queue.press(3, ShiftLeft, &HashSet::from([KeyD]));
        for id in [None, Some(4)] {
            assert_eq!(
                queue.sample(&HashSet::new(), id, true),
                (Axes::default(), false)
            );
        }
        queue.clear();
        assert_eq!(
            queue.sample(&HashSet::new(), Some(3), true),
            (Axes::default(), false)
        );
    }
}
