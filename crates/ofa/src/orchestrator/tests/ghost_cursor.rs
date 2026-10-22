use crate::orchestrator::ghost_cursor::{AgentCursor, GhostCursorRegistry};

#[test]
fn update_and_query_agent_cursors() {
    let mut registry = GhostCursorRegistry::new();
    assert!(registry.is_empty());

    let cursor1 = AgentCursor::new("agent-1", "wt-1", "src/auth.rs", 45, 12, "#3b82f6")
        .with_thought("Refactoring jwt verification logic");
    registry.update_cursor(cursor1);

    assert_eq!(registry.len(), 1);
    let auth_cursors = registry.cursors_for_file("src/auth.rs");
    assert_eq!(auth_cursors.len(), 1);
    assert_eq!(
        auth_cursors[0].thought_bubble.as_deref(),
        Some("Refactoring jwt verification logic")
    );

    // Update cursor position for same agent
    let cursor1_moved = AgentCursor::new("agent-1", "wt-1", "src/auth.rs", 48, 4, "#3b82f6");
    registry.update_cursor(cursor1_moved);
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.cursors_for_file("src/auth.rs")[0].line, 48);

    // Remove cursor
    assert!(registry.remove_cursor("agent-1"));
    assert_eq!(registry.len(), 0);
}

#[test]
fn detects_cursor_conflicts_on_adjacent_lines() {
    let mut registry = GhostCursorRegistry::new();

    let a1 = AgentCursor::new("agent-frontend", "wt-1", "src/main.rs", 100, 5, "#10b981");
    let a2 = AgentCursor::new("agent-backend", "wt-2", "src/main.rs", 102, 1, "#f59e0b");
    let a3 = AgentCursor::new("agent-docs", "wt-3", "README.md", 10, 1, "#8b5cf6");

    registry.update_cursor(a1);
    registry.update_cursor(a2);
    registry.update_cursor(a3);

    // Threshold of 3 lines: lines 100 and 102 are 2 lines apart -> collision!
    let conflicts = registry.detect_conflicts(3);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].file_path, "src/main.rs");
    assert_eq!(conflicts[0].distance, 2);

    // Threshold of 1 line: lines 100 and 102 are 2 lines apart -> no collision!
    let tight_conflicts = registry.detect_conflicts(1);
    assert!(tight_conflicts.is_empty());
}
