#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanStep {
    pub title: String,
    pub done: bool,
}

/// An ordered checklist the agent works through and shows to the person.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<PlanStep>,
}

impl Plan {
    #[must_use]
    pub fn new(titles: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            steps: titles
                .into_iter()
                .map(|t| PlanStep {
                    title: t.into(),
                    done: false,
                })
                .collect(),
        }
    }

    #[must_use]
    pub fn next_pending(&self) -> Option<&PlanStep> {
        self.steps.iter().find(|s| !s.done)
    }

    /// Marks the first pending step done; returns whether one existed.
    pub fn complete_next(&mut self) -> bool {
        self.steps
            .iter_mut()
            .find(|s| !s.done)
            .map(|s| s.done = true)
            .is_some()
    }
}
