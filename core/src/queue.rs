use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    Off,
    All,
    One,
}

/// Playback queue with shuffle and repeat rules.
/// Holds track ids only; the player resolves ids to files.
#[derive(Clone, Debug)]
pub struct Queue {
    items: Vec<String>,
    current: Option<usize>,
    history: Vec<usize>,
    played: Vec<bool>,
    shuffle: bool,
    repeat: Repeat,
    seed: u64,
}

impl Default for Queue {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            current: None,
            history: Vec::new(),
            played: Vec::new(),
            shuffle: false,
            repeat: Repeat::Off,
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl Queue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn current_id(&self) -> Option<&str> {
        self.current.and_then(|i| self.items.get(i)).map(|s| s.as_str())
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    pub fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
        if on {
            if let Some(c) = self.current {
                if let Some(p) = self.played.get_mut(c) {
                    *p = true;
                }
            }
        }
    }

    /// Replace the whole queue and select the starting item.
    pub fn set_items(&mut self, items: Vec<String>, start: Option<usize>, shuffle: bool) {
        self.items = items;
        self.played = vec![false; self.items.len()];
        self.history.clear();
        self.shuffle = shuffle;
        self.current = match start {
            Some(i) if i < self.items.len() => Some(i),
            _ => None,
        };
        if let Some(c) = self.current {
            self.played[c] = true;
        }
    }

    /// Jump to an item and play it (e.g. double-click in the library).
    pub fn jump_to(&mut self, index: usize) -> Option<String> {
        if index >= self.items.len() {
            return None;
        }
        if let Some(old) = self.current {
            if old != index {
                self.history.push(old);
            }
        }
        self.current = Some(index);
        self.played[index] = true;
        self.items.get(index).cloned()
    }

    /// Add items to the end of the queue. When the queue was idle, the first new item
    /// becomes current and its id is returned so the caller can start playback.
    pub fn append(&mut self, ids: &[String]) -> Option<String> {
        if ids.is_empty() {
            return None;
        }
        let start = self.items.len();
        let was_idle = self.current.is_none();
        self.items.extend(ids.iter().cloned());
        self.played.resize(self.items.len(), false);
        if was_idle {
            self.current = Some(start);
            self.played[start] = true;
            Some(self.items[start].clone())
        } else {
            None
        }
    }

    fn insert_at(&mut self, pos: usize, id: String) {
        let pos = pos.min(self.items.len());
        self.items.insert(pos, id);
        self.played.insert(pos, false);
        for h in &mut self.history {
            if *h >= pos {
                *h += 1;
            }
        }
        if let Some(c) = self.current {
            if c >= pos {
                self.current = Some(c + 1);
            }
        }
    }

    /// Insert a track right after the current one. Returns its id when it should start
    /// playing right away (the queue was empty).
    pub fn play_next(&mut self, id: &str) -> Option<String> {
        let pos = match self.current {
            Some(c) => c + 1,
            None => 0,
        };
        self.insert_at(pos, id.to_string());
        if self.current.is_none() {
            self.current = Some(pos);
            self.played[pos] = true;
            return Some(id.to_string());
        }
        None
    }

    /// Remove an item. If it was the current item, playback should stop.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() {
            return false;
        }
        self.items.remove(index);
        self.played.remove(index);
        self.history.retain(|h| *h != index);
        for h in &mut self.history {
            if *h > index {
                *h -= 1;
            }
        }
        let removed_current = self.current == Some(index);
        match self.current {
            Some(c) if c == index => self.current = None,
            Some(c) if c > index => self.current = Some(c - 1),
            _ => {}
        }
        removed_current
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.played.clear();
        self.history.clear();
        self.current = None;
    }

    fn next_random(&mut self) -> usize {
        // xorshift64*
        let mut x = self.seed;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.seed = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize
    }

    /// Move to the next track. `auto` is true when the current track ended by itself
    /// (repeat-one then replays it); manual "Next" always moves on.
    /// Returns the id to play, or None when playback should stop.
    pub fn advance(&mut self, auto: bool) -> Option<String> {
        if self.items.is_empty() {
            return None;
        }
        let cur = match self.current {
            Some(c) if c < self.items.len() => c,
            _ => {
                self.current = Some(0);
                self.played[0] = true;
                return Some(self.items[0].clone());
            }
        };
        if auto && self.repeat == Repeat::One {
            return Some(self.items[cur].clone());
        }

        let next = if self.shuffle {
            let unplayed: Vec<usize> = (0..self.items.len())
                .filter(|i| !self.played[*i])
                .collect();
            if unplayed.is_empty() {
                if self.repeat != Repeat::All {
                    return None;
                }
                self.played.iter_mut().for_each(|p| *p = false);
                self.played[cur] = true;
                let candidates: Vec<usize> = (0..self.items.len())
                    .filter(|i| *i != cur)
                    .collect();
                if candidates.is_empty() {
                    cur
                } else {
                    candidates[self.next_random() % candidates.len()]
                }
            } else {
                unplayed[self.next_random() % unplayed.len()]
            }
        } else {
            let n = cur + 1;
            if n >= self.items.len() {
                if self.repeat == Repeat::All {
                    0
                } else {
                    return None;
                }
            } else {
                n
            }
        };

        self.history.push(cur);
        self.current = Some(next);
        self.played[next] = true;
        Some(self.items[next].clone())
    }

    /// Append tracks chosen by autoplay and move to the first of them.
    /// Returns the id to play, or None when nothing was appended.
    pub fn extend(&mut self, ids: &[String]) -> Option<String> {
        if ids.is_empty() {
            return None;
        }
        let start = self.items.len();
        self.items.extend(ids.iter().cloned());
        self.played.resize(self.items.len(), false);
        if self.shuffle {
            // Do not jump back into the old part of the queue in shuffle mode.
            for p in self.played[..start].iter_mut() {
                *p = true;
            }
        }
        if self.current.is_none() {
            self.current = Some(start);
            self.played[start] = true;
            return Some(self.items[start].clone());
        }
        self.advance(false)
    }

    /// Go back in history, or restart the current track when there is no history.
    pub fn previous(&mut self) -> Option<String> {
        let cur = self.current?;
        if let Some(prev) = self.history.pop() {
            if prev < self.items.len() {
                self.current = Some(prev);
                self.played[prev] = true;
                return Some(self.items[prev].clone());
            }
        }
        self.items.get(cur).cloned()
    }

    #[cfg(test)]
    pub fn set_seed(&mut self, seed: u64) {
        self.seed = seed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("t{i}")).collect()
    }

    #[test]
    fn sequential_next_and_repeat() {
        let mut q = Queue::new();
        q.set_items(ids(3), Some(0), false);
        assert_eq!(q.current_id(), Some("t0"));
        assert_eq!(q.advance(true).as_deref(), Some("t1"));
        assert_eq!(q.advance(false).as_deref(), Some("t2"));
        assert_eq!(q.advance(true), None); // end, repeat off
        q.set_repeat(Repeat::All);
        assert_eq!(q.advance(true).as_deref(), Some("t0")); // wraps
    }

    #[test]
    fn repeat_one_replays_only_on_auto() {
        let mut q = Queue::new();
        q.set_items(ids(3), Some(1), false);
        q.set_repeat(Repeat::One);
        assert_eq!(q.advance(true).as_deref(), Some("t1"));
        assert_eq!(q.advance(false).as_deref(), Some("t2"));
    }

    #[test]
    fn previous_restarts_then_goes_back() {
        let mut q = Queue::new();
        q.set_items(ids(3), Some(0), false);
        q.advance(true);
        q.advance(true);
        assert_eq!(q.current_id(), Some("t2"));
        assert_eq!(q.previous().as_deref(), Some("t1"));
        assert_eq!(q.previous().as_deref(), Some("t0"));
        assert_eq!(q.previous().as_deref(), Some("t0")); // restart
    }

    #[test]
    fn shuffle_plays_every_track_once() {
        let mut q = Queue::new();
        q.set_seed(12345);
        q.set_items(ids(5), Some(0), true);
        let mut seen = vec![q.current_id().unwrap().to_string()];
        while let Some(id) = q.advance(true) {
            seen.push(id);
        }
        assert_eq!(seen.len(), 5);
        let mut sorted = seen.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 5);
    }

    #[test]
    fn shuffle_repeat_all_continues() {
        let mut q = Queue::new();
        q.set_seed(7);
        q.set_items(ids(2), Some(0), true);
        let a = q.advance(true);
        assert!(a.is_some());
        q.set_repeat(Repeat::All);
        for _ in 0..10 {
            assert!(q.advance(true).is_some());
        }
    }

    #[test]
    fn play_next_and_add_to_queue() {
        let mut q = Queue::new();
        let first = q.append(&ids(2));
        assert_eq!(first.as_deref(), Some("t0")); // idle queue starts playing
        assert_eq!(q.play_next("x"), None);
        assert_eq!(q.items(), &["t0", "x", "t1"]);
        assert_eq!(q.advance(true).as_deref(), Some("x"));
        assert_eq!(q.advance(true).as_deref(), Some("t1"));
    }

    #[test]
    fn remove_current_stops_and_fixes_index() {
        let mut q = Queue::new();
        let list = ids(3);
        q.set_items(list, Some(1), false);
        assert!(!q.remove(2));
        assert_eq!(q.current_index(), Some(1));
        assert!(q.remove(1));
        assert_eq!(q.current_index(), None);
        assert_eq!(q.items(), &["t0"]);
    }

    #[test]
    fn jump_to_history() {
        let mut q = Queue::new();
        q.set_items(ids(3), Some(0), false);
        q.jump_to(2);
        assert_eq!(q.current_id(), Some("t2"));
        assert_eq!(q.previous().as_deref(), Some("t0"));
    }

    #[test]
    fn extend_moves_to_new_tracks() {
        let mut q = Queue::new();
        q.set_items(ids(2), Some(0), false);
        assert_eq!(q.advance(true).as_deref(), Some("t1"));
        assert_eq!(q.advance(true), None);
        let new_ids = vec!["a".to_string(), "b".to_string()];
        assert_eq!(q.extend(&new_ids).as_deref(), Some("a"));
        assert_eq!(q.advance(true).as_deref(), Some("b"));
        assert_eq!(q.advance(true), None);
        assert_eq!(q.extend(&[]), None);

        // Shuffle: new tracks are picked before the old ones come back.
        let mut q = Queue::new();
        q.set_seed(99);
        q.set_items(ids(2), Some(0), true);
        assert_eq!(q.advance(true).as_deref(), Some("t1"));
        assert_eq!(q.advance(true), None);
        let next = q.extend(&["a".to_string(), "b".to_string()]).unwrap();
        assert!(next == "a" || next == "b", "{next}");
    }
}
