//! What plays, in which order.

use rand::seq::SliceRandom;

use crate::api::model::Track;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Debug, Default)]
pub struct Queue {
    tracks: Vec<Track>,
    /// Indices into `tracks` in playing order.
    order: Vec<usize>,
    at: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
}

impl Queue {
    /// Replaces the queue with the playable tracks of a list, starting at `start`.
    pub fn set(&mut self, tracks: &[Track], start: usize) {
        let first = tracks.get(start).map(|track| track.urn.clone());
        self.tracks = tracks
            .iter()
            .filter(|track| !track.is_blocked())
            .cloned()
            .collect();
        self.order = (0..self.tracks.len()).collect();
        self.at = self
            .tracks
            .iter()
            .position(|track| Some(&track.urn) == first.as_ref())
            .unwrap_or(0);
        if self.shuffle {
            self.mix();
        }
    }

    /// Shuffles everything but the current track, which moves to the front.
    fn mix(&mut self) {
        let Some(&current) = self.order.get(self.at) else {
            return;
        };
        self.order.retain(|&index| index != current);
        self.order.shuffle(&mut rand::rng());
        self.order.insert(0, current);
        self.at = 0;
    }

    pub fn toggle_shuffle(&mut self) {
        self.shuffle = !self.shuffle;
        if self.shuffle {
            self.mix();
        } else if let Some(&current) = self.order.get(self.at) {
            self.order = (0..self.tracks.len()).collect();
            self.at = current;
        }
    }

    pub fn current(&self) -> Option<&Track> {
        self.tracks.get(*self.order.get(self.at)?)
    }

    /// Position of the following track. `skip` is the user pressing "next", which leaves
    /// a repeated track.
    fn following(&self, skip: bool) -> Option<usize> {
        if self.order.is_empty() {
            return None;
        }
        match self.repeat {
            Repeat::One if !skip => Some(self.at),
            Repeat::Off if self.at + 1 >= self.order.len() => None,
            _ => Some((self.at + 1) % self.order.len()),
        }
    }

    pub fn peek(&self) -> Option<&Track> {
        self.tracks.get(self.order[self.following(false)?])
    }

    pub fn advance(&mut self, skip: bool) -> bool {
        match self.following(skip) {
            Some(at) => {
                self.at = at;
                true
            }
            None => false,
        }
    }

    pub fn back(&mut self) -> bool {
        match (self.at, self.repeat) {
            (0, Repeat::All) if !self.order.is_empty() => self.at = self.order.len() - 1,
            (0, _) => return false,
            _ => self.at -= 1,
        }
        true
    }

    /// Tracks after the current one, with their place in the queue.
    pub fn upcoming(&self) -> impl Iterator<Item = (usize, &Track)> {
        self.order
            .iter()
            .enumerate()
            .skip(self.at + 1)
            .map(|(place, &index)| (place, &self.tracks[index]))
    }

    pub fn jump(&mut self, place: usize) -> bool {
        let valid = place < self.order.len();
        if valid {
            self.at = place;
        }
        valid
    }

    /// Plays a track right after the current one.
    pub fn insert_next(&mut self, track: Track) {
        if track.is_blocked() {
            return;
        }
        self.tracks.push(track);
        let place = (self.at + 1).min(self.order.len());
        self.order.insert(place, self.tracks.len() - 1);
    }

    /// Adds tracks that are not queued yet. Returns whether any were new.
    pub fn extend(&mut self, tracks: Vec<Track>) -> bool {
        let before = self.tracks.len();
        for track in tracks {
            if !track.is_blocked() && self.tracks.iter().all(|queued| queued.urn != track.urn) {
                self.order.push(self.tracks.len());
                self.tracks.push(track);
            }
        }
        self.tracks.len() > before
    }

    /// Adds more of the list that is playing: in its order, or shuffled among what is to come.
    /// The very next track stays, as it may be loaded already.
    pub fn join(&mut self, tracks: &[Track]) {
        let mut known: std::collections::HashSet<String> =
            self.tracks.iter().map(|track| track.urn.clone()).collect();
        for track in tracks {
            if track.is_blocked() || !known.insert(track.urn.clone()) {
                continue;
            }
            let end = self.order.len();
            let place = match self.shuffle {
                true => rand::random_range((self.at + 2).min(end)..=end),
                false => end,
            };
            self.order.insert(place, self.tracks.len());
            self.tracks.push(track.clone());
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::model::Access;

    #[test]
    fn songs_that_load_later_are_shuffled_in_and_keep_the_next_one() {
        let all = tracks(200);
        let mut queue = Queue {
            shuffle: true,
            ..Queue::default()
        };
        queue.set(&all[..20], 3);
        let next = queue.peek().unwrap().urn.clone();
        queue.join(&all);
        assert_eq!(queue.peek().unwrap().urn, next);
        let coming: Vec<usize> = queue
            .upcoming()
            .map(|(_, track)| track.urn.parse().unwrap())
            .collect();
        assert_eq!(coming.len(), 199);
        // Not simply behind the first 20.
        assert!(coming[..30].iter().any(|&urn| urn >= 20));
        queue.toggle_shuffle();
        assert_eq!(now(&queue), "3");
        assert_eq!(queue.peek().unwrap().urn, "4");
    }

    fn tracks(count: usize) -> Vec<Track> {
        (0..count)
            .map(|n| Track {
                urn: n.to_string(),
                ..Track::default()
            })
            .collect()
    }

    fn now(queue: &Queue) -> &str {
        &queue.current().unwrap().urn
    }

    #[test]
    fn blocked_tracks_are_left_out_without_shifting_the_start() {
        let mut list = tracks(4);
        list[0].access = Access::Blocked;
        let mut queue = Queue::default();
        queue.set(&list, 2);
        assert_eq!(now(&queue), "2");
        assert!(queue.advance(false));
        assert_eq!(now(&queue), "3");
        assert!(!queue.advance(false));
    }

    #[test]
    fn shuffle_plays_everything_once_and_switching_off_keeps_the_track() {
        let mut queue = Queue::default();
        queue.set(&tracks(20), 5);
        queue.toggle_shuffle();
        let mut seen = vec![now(&queue).to_owned()];
        while queue.advance(false) {
            seen.push(now(&queue).to_owned());
        }
        assert_eq!(seen[0], "5");
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 20);
        let last = now(&queue).to_owned();
        queue.toggle_shuffle();
        assert_eq!(now(&queue), last);
    }

    #[test]
    fn repeat_one_repeats_by_itself_but_can_be_skipped() {
        let mut queue = Queue::default();
        queue.set(&tracks(2), 0);
        queue.repeat = Repeat::One;
        queue.advance(false);
        assert_eq!(now(&queue), "0");
        queue.advance(true);
        assert_eq!(now(&queue), "1");
    }

    #[test]
    fn repeat_all_wraps_both_ways() {
        let mut queue = Queue::default();
        queue.set(&tracks(3), 0);
        queue.repeat = Repeat::All;
        assert!(queue.back());
        assert_eq!(now(&queue), "2");
        assert!(queue.advance(false));
        assert_eq!(now(&queue), "0");
    }

    #[test]
    fn play_next_comes_right_after_and_extend_skips_known_tracks() {
        let mut queue = Queue::default();
        queue.set(&tracks(3), 0);
        queue.insert_next(Track {
            urn: "x".into(),
            ..Track::default()
        });
        assert_eq!(queue.peek().unwrap().urn, "x");
        assert!(!queue.extend(tracks(2)));
        assert!(queue.extend(tracks(5)));
        assert_eq!(queue.upcoming().count(), 5);
    }

    #[test]
    fn an_empty_queue_does_nothing() {
        let mut queue = Queue {
            repeat: Repeat::All,
            ..Queue::default()
        };
        assert!(queue.peek().is_none() && !queue.advance(true) && !queue.back());
        queue.toggle_shuffle();
    }
}
