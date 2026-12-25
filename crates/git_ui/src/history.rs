// Adapted for Nakroth from rokartur/rscode ca46d3a, native/crates/app/src/workbench/scm_actions.rs.
// Apache-2.0. See third-party/rscode for copyright and license notices.
const INPUT_HISTORY_CAPACITY: usize = 100;
/// base/common/history.ts `HistoryNavigator2<string>`: unique values, oldest first, the last one the draft, and a
/// cursor.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryNavigator {
    values: Vec<String>,
    cursor: usize,
}

impl HistoryNavigator {
    pub fn new(history: &[String]) -> Self {
        let mut navigator = HistoryNavigator {
            values: vec![history.first().cloned().unwrap_or_default()],
            cursor: 0,
        };
        for value in history.iter().skip(1) {
            navigator.add(value.clone());
        }
        navigator
    }

    pub fn add(&mut self, value: String) {
        let existing = self.values.iter().position(|known| *known == value);
        self.values.push(value);
        if let Some(index) = existing {
            self.values.remove(index);
        }
        if self.values.len() > INPUT_HISTORY_CAPACITY {
            self.values
                .drain(..self.values.len() - INPUT_HISTORY_CAPACITY);
        }
        self.cursor = self.values.len() - 1;
    }

    /// `replaceLast`: the old last value.
    pub fn replace_last(&mut self, value: &str) -> String {
        let last = self.values.len() - 1;
        if self.values[last] == value {
            return value.to_string();
        }
        let old = std::mem::replace(&mut self.values[last], value.to_string());
        if let Some(index) = self.values[..last].iter().position(|known| known == value) {
            self.values.remove(index);
            if index < self.cursor {
                self.cursor -= 1;
            }
        }
        old
    }

    pub fn is_at_end(&self) -> bool {
        self.cursor == self.values.len() - 1
    }

    pub fn current(&self) -> &str {
        &self.values[self.cursor]
    }

    pub fn previous(&mut self) -> &str {
        self.cursor = self.cursor.saturating_sub(1);
        self.current()
    }

    pub fn next(&mut self) -> &str {
        self.cursor = (self.cursor + 1).min(self.values.len() - 1);
        self.current()
    }

    pub fn has(&self, value: &str) -> bool {
        self.values.iter().any(|known| known == value)
    }

    pub fn reset_cursor(&mut self) {
        self.cursor = self.values.len() - 1;
    }

    pub fn navigate(&mut self, draft: &str, previous: bool) -> String {
        if self.is_at_end() && !previous {
            return draft.to_owned();
        }
        if self.is_at_end() || !self.has(draft) {
            self.replace_last(draft);
            self.reset_cursor();
        }
        if previous {
            self.previous()
        } else {
            self.next()
        }
        .to_owned()
    }

    pub fn committed(&mut self, message: &str) {
        self.add(message.to_owned());
        self.add(String::new());
    }
}

impl Default for HistoryNavigator {
    fn default() -> Self {
        Self::new(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn messages_deduplicate_and_preserve_draft() {
        let mut history = HistoryNavigator::default();
        for item in ["one", "two", "one"] {
            history.committed(item);
        }
        assert_eq!(history.navigate("draft", true), "one");
        assert_eq!(history.navigate("one", true), "two");
        assert_eq!(history.navigate("two", false), "one");
        assert_eq!(history.navigate("one", false), "draft");
        for n in 0..200 {
            history.committed(&n.to_string());
        }
        assert_eq!(history.values.len(), INPUT_HISTORY_CAPACITY);
    }
}
