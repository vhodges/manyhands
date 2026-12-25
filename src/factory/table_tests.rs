//! A table of rows for the dispatcher's tests: every row runs, and the test
//! fails at the end naming each row that did not hold, with the count, so that
//! a run against a stub shows every row red (R-16).

/// The checks of one row: it holds when every check does. Only the modules that
/// run on Unix use it.
#[cfg(unix)]
pub(super) struct Checks(Vec<String>);

#[cfg(unix)]
impl Checks {
    pub(super) fn new() -> Self {
        Self(Vec::new())
    }

    pub(super) fn that(&mut self, what: &str, held: bool) {
        if !held {
            self.0.push(what.to_owned());
        }
    }

    pub(super) fn equal<T: PartialEq + std::fmt::Debug>(
        &mut self,
        what: &str,
        seen: T,
        expected: T,
    ) {
        if seen != expected {
            self.0
                .push(format!("{what}: saw {seen:?}, expected {expected:?}"));
        }
    }
}

pub(super) struct Rows {
    total: usize,
    red: Vec<String>,
    held: Vec<String>,
}

impl Rows {
    pub(super) fn new() -> Self {
        Self {
            total: 0,
            red: Vec::new(),
            held: Vec::new(),
        }
    }

    /// A row that holds when `held`.
    pub(super) fn row(&mut self, label: &str, held: bool) {
        self.total += 1;
        if held {
            self.held.push(label.to_owned());
        } else {
            self.red.push(label.to_owned());
        }
    }

    /// A row of several checks.
    #[cfg(unix)]
    pub(super) fn checked(&mut self, label: &str, checks: Checks) {
        self.total += 1;
        if checks.0.is_empty() {
            self.held.push(label.to_owned());
        } else {
            self.red.push(format!("{label}: {}", checks.0.join("; ")));
        }
    }

    /// A row that compares what was seen with what was expected.
    #[cfg(unix)]
    pub(super) fn equal<T: PartialEq + std::fmt::Debug>(
        &mut self,
        label: &str,
        seen: T,
        expected: T,
    ) {
        self.total += 1;
        if seen == expected {
            self.held.push(label.to_owned());
        } else {
            self.red
                .push(format!("{label}: saw {seen:?}, expected {expected:?}"));
        }
    }

    pub(super) fn finish(self) {
        assert!(
            self.red.is_empty(),
            "{} of {} rows red:\n{}\nrows that held: {:?}",
            self.red.len(),
            self.total,
            self.red.join("\n"),
            self.held
        );
    }
}
