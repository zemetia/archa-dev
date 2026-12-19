/// What the last model turn asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    /// The model wants to call a tool: keep looping.
    ToolCall,
    /// The model produced a final answer.
    Final,
}

/// Loop policy. The driver (api layer) owns IO; this only decides whether to continue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentLoop {
    pub max_steps: u32,
}

impl Default for AgentLoop {
    fn default() -> Self {
        Self { max_steps: 25 }
    }
}

impl AgentLoop {
    /// `step` is the number of model turns already taken.
    #[must_use]
    pub fn should_continue(&self, step: u32, last: StepOutcome) -> bool {
        last == StepOutcome::ToolCall && step < self.max_steps
    }
}
