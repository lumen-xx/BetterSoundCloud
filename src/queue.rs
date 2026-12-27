//! What plays, in which order.

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

use crate::api::model::Track;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

    /// The songs around the current one in playing order, and which of them is current.
    pub fn around(&self, before: usize, after: usize) -> (Vec<&Track>, usize) {
        let first = self.at.saturating_sub(before);
        let near = self
            .order
            .iter()
            .skip(first)
            .take(self.at - first + 1 + after);
        (
            near.map(|&index| &self.tracks[index]).collect(),
            self.at - first,
        )
    }

    /// Brings back songs in the order they had, without shuffling them anew.
    pub fn restore(&mut self, tracks: Vec<Track>, at: usize, shuffle: bool, repeat: Repeat) {
        self.at = at.min(tracks.len().saturating_sub(1));
        self.order = (0..tracks.len()).collect();
        self.tracks = tracks;
        self.shuffle = shuffle;
        self.repeat = repeat;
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

    /// The next few tracks, to load them early.
    pub fn ahead(&self, count: usize) -> Vec<Track> {
        let mut ahead: Vec<Track> = self.peek().into_iter().cloned().collect();
        for (_, track) in self.upcoming().take(count) {
            if ahead.len() < count && ahead.iter().all(|known| known.urn != track.urn) {
                ahead.push(track.clone());
            }
        }
        ahead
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

    /// How many tracks follow the current one.
    pub fn coming(&self) -> usize {
        self.order.len().saturating_sub(self.at + 1)
    }

    /// Whether this track is still waiting at this place.
    fn waits(&self, place: usize, urn: &str) -> bool {
        place > self.at
            && self
                .order
                .get(place)
                .is_some_and(|&index| self.tracks[index].urn == urn)
    }

    /// Moves a waiting track in front of the `before`th of the next tracks.
    pub fn shift(&mut self, place: usize, urn: &str, before: usize) {
        if !self.waits(place, urn) {
            return;
        }
        let index = self.order.remove(place);
        let to = self.at + 1 + before;
        let to = if to > place { to - 1 } else { to };
        self.order.insert(to.min(self.order.len()), index);
    }

    /// Takes a waiting track out.
    pub fn remove(&mut self, place: usize) {
        if place <= self.at || place >= self.order.len() {
            return;
        }
        let gone = self.order.remove(place);
        self.tracks.remove(gone);
        for index in &mut self.order {
            *index -= usize::from(*index > gone);
        }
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
        self.insert(0, track);
    }

    /// Adds a track in front of the `before`th of the next tracks.
    pub fn insert(&mut self, before: usize, track: Track) {
        if track.is_blocked() {
            return;
        }
        self.tracks.push(track);
        let place = (self.at + 1 + before).min(self.order.len());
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
    fn waiting_tracks_can_be_moved_added_and_taken_out() {
        let order =
            |queue: &Queue| -> String { queue.upcoming().map(|(_, t)| t.urn.as_str()).collect() };
        let mut queue = Queue::default();
        queue.set(&tracks(6), 1);
        assert_eq!((order(&queue).as_str(), queue.coming()), ("2345", 4));
        queue.shift(2, "2", 3);
        assert_eq!(order(&queue), "3425");
        queue.shift(5, "5", 0);
        assert_eq!(order(&queue), "5342");
        // Its own place, a track that has moved on, and the playing one.
        queue.shift(3, "3", 2);
        queue.shift(3, "4", 0);
        queue.shift(1, "1", 3);
        assert_eq!(order(&queue), "5342");
        let x = Track {
            urn: "x".into(),
            ..Track::default()
        };
        queue.insert(4, x);
        assert_eq!(order(&queue), "5342x");
        queue.remove(3);
        queue.remove(1);
        assert_eq!(order(&queue), "542x");
        assert_eq!(now(&queue), "1");
        queue.jump(5);
        assert_eq!(now(&queue), "x");
    }

    #[test]
    fn the_next_few_songs_are_known_early_even_after_a_shuffle() {
        let mut queue = Queue::default();
        queue.set(&tracks(9), 0);
        let urns = |queue: &Queue| -> Vec<String> {
            queue.ahead(3).into_iter().map(|track| track.urn).collect()
        };
        assert_eq!(urns(&queue), ["1", "2", "3"]);
        queue.toggle_shuffle();
        let coming: Vec<_> = queue.upcoming().map(|(_, t)| t.urn.clone()).collect();
        assert_eq!(urns(&queue), coming[..3]);
        queue.jump(8);
        assert!(urns(&queue).is_empty());
    }

    #[test]
    fn the_songs_around_come_back_in_their_shuffled_order() {
        let mut queue = Queue {
            shuffle: true,
            ..Queue::default()
        };
        queue.set(&tracks(40), 3);
        queue.jump(12);
        let (near, at) = queue.around(5, 10);
        assert_eq!((near.len(), at), (16, 5));
        let near: Vec<Track> = near.into_iter().cloned().collect();
        let coming: Vec<String> = near[6..].iter().map(|track| track.urn.clone()).collect();
        let mut back = Queue::default();
        back.restore(near, at, true, Repeat::All);
        assert_eq!(back.current(), queue.current());
        let next: Vec<String> = back.upcoming().map(|(_, t)| t.urn.clone()).collect();
        assert_eq!(next, coming);
        assert_eq!(Queue::default().around(5, 10).0.len(), 0);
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
