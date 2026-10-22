use crate::orchestrator::pipeline::{Pipeline, PipelineStep, StepStatus};

#[test]
fn pipeline_advances_through_sequential_stages() {
    let steps = vec![
        PipelineStep::new("Plan", "claude-3-5-sonnet", "Create plan for task"),
        PipelineStep::new("Code", "claude-3-5-sonnet", "Implement the plan"),
        PipelineStep::new("Review", "claude-3-5-haiku", "Review the implementation"),
    ];

    let mut pipeline = Pipeline::new("pipe-1", "Full Auto Feature", steps);
    assert_eq!(pipeline.steps.len(), 3);
    assert_eq!(pipeline.current_step_index, 0);
    assert!(!pipeline.is_completed());

    // Step 1: Plan
    assert_eq!(pipeline.current_step().unwrap().name, "Plan");
    pipeline.start_current();
    assert_eq!(pipeline.current_step().unwrap().status, StepStatus::Running);

    pipeline.advance(Some("Plan doc ready".into())).unwrap();
    assert_eq!(pipeline.steps[0].status, StepStatus::Completed);
    assert_eq!(pipeline.steps[0].output.as_deref(), Some("Plan doc ready"));

    // Step 2: Code
    assert_eq!(pipeline.current_step_index, 1);
    assert_eq!(pipeline.current_step().unwrap().name, "Code");
    pipeline.start_current();
    pipeline.advance(Some("Code committed".into())).unwrap();
    assert_eq!(pipeline.steps[1].status, StepStatus::Completed);

    // Step 3: Review
    assert_eq!(pipeline.current_step_index, 2);
    assert_eq!(pipeline.current_step().unwrap().name, "Review");
    pipeline.start_current();
    pipeline.advance(Some("LGTM".into())).unwrap();
    assert_eq!(pipeline.steps[2].status, StepStatus::Completed);

    // Finished
    assert!(pipeline.is_completed());
    assert_eq!(pipeline.current_step(), None);
}

#[test]
fn pipeline_handles_failure_cleanly() {
    let steps = vec![
        PipelineStep::new("Build", "model-a", "Compile workspace"),
        PipelineStep::new("Deploy", "model-b", "Push to server"),
    ];
    let mut pipeline = Pipeline::new("pipe-2", "Build and Deploy", steps);
    pipeline.start_current();
    pipeline.fail_current("Build syntax error: mismatched types");

    assert_eq!(pipeline.steps[0].status, StepStatus::Failed);
    assert_eq!(
        pipeline.steps[0].output.as_deref(),
        Some("Build syntax error: mismatched types")
    );
    assert!(!pipeline.is_completed());
}
