//! Agent workflow pipelines for chained and sequential execution.
//!
//! Models multi-step autonomous processes (e.g. Plan -> Code -> Review -> Test)
//! tracking execution state, inter-stage artifacts, and progress.

#![allow(dead_code)]

/// The state of an individual stage in a pipeline.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StepStatus {
    Pending,
    Running,
    AwaitingApproval,
    Completed,
    Failed,
}

/// An individual step in an agent pipeline.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PipelineStep {
    pub(crate) name: String,
    pub(crate) agent_model: String,
    pub(crate) prompt_template: String,
    pub(crate) status: StepStatus,
    pub(crate) output: Option<String>,
}

#[allow(dead_code)]
impl PipelineStep {
    pub(crate) fn new(
        name: impl Into<String>,
        agent_model: impl Into<String>,
        prompt_template: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            agent_model: agent_model.into(),
            prompt_template: prompt_template.into(),
            status: StepStatus::Pending,
            output: None,
        }
    }
}

/// A coordinated series of agent steps executed sequentially.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pipeline {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) steps: Vec<PipelineStep>,
    pub(crate) current_step_index: usize,
}

#[allow(dead_code)]
impl Pipeline {
    pub(crate) fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        steps: Vec<PipelineStep>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            steps,
            current_step_index: 0,
        }
    }

    /// The step currently being executed, or `None` if the pipeline finished.
    pub(crate) fn current_step(&self) -> Option<&PipelineStep> {
        self.steps.get(self.current_step_index)
    }

    /// Marks the current step as running.
    pub(crate) fn start_current(&mut self) {
        if let Some(step) = self.steps.get_mut(self.current_step_index) {
            step.status = StepStatus::Running;
        }
    }

    /// Completes the current step with optional output artifact and moves to next step.
    pub(crate) fn advance(&mut self, output: Option<String>) -> Result<(), &'static str> {
        let step = self
            .steps
            .get_mut(self.current_step_index)
            .ok_or("no active step")?;
        step.status = StepStatus::Completed;
        step.output = output;
        self.current_step_index += 1;
        Ok(())
    }

    /// Fails the current step with error details.
    pub(crate) fn fail_current(&mut self, reason: impl Into<String>) {
        if let Some(step) = self.steps.get_mut(self.current_step_index) {
            step.status = StepStatus::Failed;
            step.output = Some(reason.into());
        }
    }

    /// Returns whether all steps in the pipeline have completed.
    pub(crate) fn is_completed(&self) -> bool {
        !self.steps.is_empty()
            && self.current_step_index >= self.steps.len()
            && self.steps.iter().all(|s| s.status == StepStatus::Completed)
    }
}
