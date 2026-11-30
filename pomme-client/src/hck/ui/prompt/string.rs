use winit::keyboard::KeyCode;

use super::config::StringPromptOptions;

type FuzzyScore = (usize, usize, usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptSelection {
    Input,
    Candidate(usize),
    None,
}

#[derive(Debug, Clone)]
pub struct PromptSuggestion {
    pub text: String,
    pub selected: bool,
}

pub struct StringInputState {
    options: StringPromptOptions,

    /// Original indices into options.match_list, in display order.
    matches: Vec<usize>,

    selection: PromptSelection,
}

impl StringInputState {
    pub fn new(options: StringPromptOptions, input: &str) -> Self {
        let mut state = Self {
            options,
            matches: Vec::new(),
            selection: PromptSelection::None,
        };

        state.on_edit(input);
        state
    }

    pub fn has_candidates(&self) -> bool {
        !self.options.match_list.is_empty()
    }

    pub fn is_input_selected(&self) -> bool {
        self.selection == PromptSelection::Input
    }

    // ---------------------------------------------------------
    // Matching
    // ---------------------------------------------------------

    fn normalize(&self, value: &str) -> String {
        if self.options.is_case_sensitive {
            value.to_owned()
        } else {
            value.to_lowercase()
        }
    }

    fn matching_indices(&self, query: &str) -> Vec<usize> {
        let query = self.normalize(query);

        if query.is_empty() {
            return (0..self.options.match_list.len()).collect();
        }

        if !self.options.is_fuzzy {
            return self
                .options
                .match_list
                .iter()
                .enumerate()
                .filter_map(|(index, candidate)| {
                    self.normalize(candidate)
                        .starts_with(&query)
                        .then_some(index)
                })
                .collect();
        }

        // Fuzzy mode keeps every candidate and sorts them by similarity.
        let mut matches: Vec<(usize, FuzzyScore)> = self
            .options
            .match_list
            .iter()
            .enumerate()
            .map(|(index, candidate)| {
                let candidate = self.normalize(candidate);
                (index, fuzzy_score(&query, &candidate))
            })
            .collect();

        // The original index provides deterministic tie-breaking.
        matches.sort_by_key(|(index, score)| (*score, *index));

        matches.into_iter().map(|(index, _)| index).collect()
    }

    /// Recalculate matches and apply the configured initial-selection policy.
    ///
    /// Called after every text modification, not after cursor movement.
    pub fn on_edit(&mut self, input: &str) {
        self.matches = self.matching_indices(input);

        self.selection = if self.options.auto_select_first {
            self.matches
                .first()
                .copied()
                .map_or_else(
                    || {
                        if self.options.accept_not_matched {
                            PromptSelection::Input
                        } else {
                            PromptSelection::None
                        }
                    },
                    PromptSelection::Candidate,
                )
        } else if self.options.accept_not_matched {
            PromptSelection::Input
        } else {
            PromptSelection::None
        };
    }

    // ---------------------------------------------------------
    // Selection
    // ---------------------------------------------------------

    fn select_input(&mut self) {
        if self.options.accept_not_matched {
            self.selection = PromptSelection::Input;
        }
    }

    fn select_first_candidate(&mut self) {
        self.selection = self.matches
            .first()
            .copied()
            .map_or(PromptSelection::None, PromptSelection::Candidate);
    }

    fn move_vertical(&mut self, direction: isize) {
        let input_count = usize::from(self.options.accept_not_matched);
        let total = input_count + self.matches.len();

        if total == 0 {
            self.selection = PromptSelection::None;
            return;
        }

        let current = match self.selection {
            PromptSelection::Input if input_count != 0 => Some(0),

            PromptSelection::Candidate(source_index) => self
                .matches
                .iter()
                .position(|index| *index == source_index)
                .map(|position| position + input_count),

            _ => None,
        };

        let next = match current {
            Some(current) if direction < 0 => current.saturating_sub(1),

            Some(current) => (current + 1).min(total - 1),

            None if direction < 0 => total - 1,

            None => 0,
        };

        if input_count != 0 && next == 0 {
            self.selection = PromptSelection::Input;
        } else {
            let candidate_position = next - input_count;
            self.selection =
                PromptSelection::Candidate(self.matches[candidate_position]);
        }
    }

    /// Ctrl+I/J/K/L selection controls.
    pub fn handle_control_key(&mut self, key: KeyCode) -> bool {
        if !self.has_candidates() {
            return false;
        }

        match key {
            KeyCode::KeyI => self.move_vertical(-1),
            KeyCode::KeyK => self.move_vertical(1),
            KeyCode::KeyJ => self.select_input(),
            KeyCode::KeyL => self.select_first_candidate(),
            _ => return false,
        }

        true
    }

    // ---------------------------------------------------------
    // Completion and submission
    // ---------------------------------------------------------

    pub fn selected_candidate_text(&self) -> Option<&str> {
        let PromptSelection::Candidate(index) = self.selection else {
            return None;
        };

        self.options.match_list.get(index).map(String::as_str)
    }

    pub fn commit(&self, input: &str) -> Result<String, &'static str> {
        match self.selection {
            PromptSelection::Input if self.options.accept_not_matched => {
                Ok(input.to_owned())
            }

            PromptSelection::Candidate(index) => {
                self.options
                    .match_list
                    .get(index)
                    .cloned()
                    .ok_or("Selected candidate no longer exists")
            }

            _ => Err("Select a matching candidate"),
        }
    }

    // ---------------------------------------------------------
    // Rendering data
    // ---------------------------------------------------------

    pub fn suggestions(&self) -> Vec<PromptSuggestion> {
        self.matches
            .iter()
            .map(|index| PromptSuggestion {
                text: self.options.match_list[*index].clone(),
                selected: self.selection == PromptSelection::Candidate(*index),
            })
            .collect()
    }

    /// Returns the displayed selection counter.
    ///
    /// The typed input has index 0. Candidates have indices 1..N.
    pub fn selection_counter(&self) -> String {
        let count = self.matches.len();

        let current = match self.selection {
            PromptSelection::Input => 0,

            PromptSelection::Candidate(index) => self
                .matches
                .iter()
                .position(|candidate| *candidate == index)
                .map_or(0, |position| position + 1),

            PromptSelection::None => return format!("-/{count}"),
        };

        format!("{current}/{count}")
    }

    pub fn should_show_counter(&self) -> bool {
        self.has_candidates()
    }
}

// =============================================================
// Fuzzy ranking
// =============================================================

/// Lower scores are better.
///
/// Edit distance is normalized by the longer string's length so
/// candidates of different lengths can be compared reasonably.
fn fuzzy_score(query: &str, candidate: &str) -> (usize, usize, usize, usize) {
    let query_chars: Vec<char> = query.chars().collect();
    let candidate_chars: Vec<char> = candidate.chars().collect();

    let distance = levenshtein(&query_chars, &candidate_chars);

    let longest = query_chars.len().max(candidate_chars.len()).max(1);
    let normalized_distance = distance.saturating_mul(1000) / longest;

    let relation = if query == candidate {
        0
    } else if candidate.starts_with(query) {
        1
    } else if candidate.contains(query) {
        2
    } else if is_subsequence(&query_chars, &candidate_chars) {
        3
    } else {
        4
    };

    (
        normalized_distance,
        relation,
        distance,
        candidate_chars.len().abs_diff(query_chars.len()),
    )
}

fn is_subsequence(query: &[char], candidate: &[char]) -> bool {
    let mut query_index = 0;

    for character in candidate {
        if query.get(query_index) == Some(character) {
            query_index += 1;
        }

        if query_index == query.len() {
            return true;
        }
    }

    query.is_empty()
}

fn levenshtein(left: &[char], right: &[char]) -> usize {
    let mut previous: Vec<usize> = (0..=right.len()).collect();

    for (left_index, left_character) in left.iter().enumerate() {
        let mut current = vec![0; right.len() + 1];
        current[0] = left_index + 1;

        for (right_index, right_character) in right.iter().enumerate() {
            let substitution_cost = usize::from(left_character != right_character);

            current[right_index + 1] = (current[right_index] + 1)
                .min(previous[right_index + 1] + 1)
                .min(previous[right_index] + substitution_cost);
        }

        previous = current;
    }

    previous[right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(
        candidates: &[&str],
        fuzzy: bool,
        auto_select_first: bool,
        accept_not_matched: bool,
    ) -> StringPromptOptions {
        StringPromptOptions {
            match_list: candidates.iter().map(|s| (*s).to_owned()).collect(),
            is_fuzzy: fuzzy,
            is_case_sensitive: false,
            accept_not_matched,
            auto_select_first,
        }
    }

    #[test]
    fn prefix_mode_filters_candidates() {
        let state = StringInputState::new(
            options(&["apple", "banana", "apricot"], false, false, true),
            "ap",
        );

        let suggestions = state.suggestions();

        assert_eq!(
            suggestions.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
            ["apple", "apricot"],
        );
    }

    #[test]
    fn fuzzy_mode_keeps_non_prefix_candidates() {
        let state = StringInputState::new(
            options(&["desktop", "discord", "minecraft"], true, false, true),
            "dsc",
        );

        assert_eq!(state.suggestions().len(), 3);
    }

    #[test]
    fn input_is_selected_by_default_when_unmatched_is_allowed() {
        let state = StringInputState::new(
            options(&["apple", "apricot"], false, false, true),
            "ap",
        );

        assert_eq!(state.selection_counter(), "0/2");
        assert!(state.suggestions().iter().all(|s| !s.selected));
    }

    #[test]
    fn first_candidate_is_selected_when_auto_select_is_enabled() {
        let state = StringInputState::new(
            options(&["apple", "apricot"], false, true, false),
            "ap",
        );

        assert_eq!(state.selection_counter(), "1/2");
        assert!(state.suggestions()[0].selected);
    }

    #[test]
    fn candidate_selection_commits_candidate() {
        let mut state = StringInputState::new(
            options(&["apple", "apricot"], false, false, true),
            "ap",
        );

        state.handle_control_key(KeyCode::KeyL);

        assert_eq!(state.commit("ap"), Ok("apple".to_owned()));
    }

    #[test]
    fn input_selection_commits_raw_input() {
        let state = StringInputState::new(
            options(&["apple", "apricot"], false, false, true),
            "ap",
        );

        assert_eq!(state.commit("ap"), Ok("ap".to_owned()));
    }

    #[test]
    fn unmatched_input_is_rejected_when_disabled() {
        let state = StringInputState::new(
            options(&["apple", "apricot"], false, false, false),
            "xyz",
        );

        assert_eq!(state.selection_counter(), "-/0");
        assert!(state.commit("xyz").is_err());
    }
}
