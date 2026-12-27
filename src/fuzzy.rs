//! Search that forgives typing mistakes.

/// How far a text is from what was typed: 0 if every word is in it as typed, more with every
/// mistake, and `None` if a word isn't in there at all. Both sides in lower case.
pub fn distance(typed: &str, text: &str) -> Option<usize> {
    typed.split_whitespace().map(|word| apart(word, text)).sum()
}

fn apart(typed: &str, text: &str) -> Option<usize> {
    if text.contains(typed) {
        return Some(0);
    }
    let typed: Vec<char> = typed.chars().collect();
    // In short words and numbers a different character makes a different word.
    let allowed = match typed.len() {
        _ if typed.iter().any(|c| c.is_numeric()) => 0,
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    };
    if allowed == 0 {
        return None;
    }
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| typed.len() > 4 || word.starts_with(typed[0]))
        .map(|word| mistakes(&typed, word))
        .min()
        .filter(|&count| count <= allowed)
}

/// The mistakes between what was typed and the beginning of a word: wrong, missing, extra and
/// swapped letters.
fn mistakes(typed: &[char], word: &str) -> usize {
    let word: Vec<char> = word.chars().take(typed.len() + 2).collect();
    let mut before = Vec::new();
    let mut last: Vec<usize> = (0..=word.len()).collect();
    for (at, letter) in typed.iter().enumerate() {
        let mut row = vec![at + 1];
        for (to, other) in word.iter().enumerate() {
            let wrong = last[to] + usize::from(letter != other);
            let mut best = wrong.min(last[to + 1] + 1).min(row[to] + 1);
            if at > 0 && to > 0 && *letter == word[to - 1] && typed[at - 1] == *other {
                let earlier: &Vec<usize> = &before;
                best = best.min(earlier[to - 1] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut last, row);
    }
    last.into_iter().min().unwrap_or(typed.len())
}

#[cfg(test)]
mod tests {
    use super::distance;

    #[test]
    fn mistakes_are_forgiven_but_other_words_are_not_found() {
        let song = "mq - demon talk (osläppt)";
        assert_eq!(distance("", song), Some(0));
        assert_eq!(distance("talk demon", song), Some(0));
        // Missing, swapped, wrong and extra letters; the word may be unfinished.
        for typed in ["demn tlk", "dmeon", "demin", "demmon", "oslapt", "deom"] {
            assert!(distance(typed, song).is_some_and(|far| far > 0), "{typed}");
        }
        for typed in ["parasyte", "demon walk", "mx", "xyz", "lemon tree"] {
            assert_eq!(distance(typed, song), None, "{typed}");
        }
        assert_eq!(distance("song 173", "song 17"), None);
    }
}
