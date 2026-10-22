#![allow(dead_code)]

//! Zoomable Infinite Workspace Canvas for multi-agent terminal grids.
//!
//! Provides a 2D coordinate space allowing developers to zoom out to view
//! dozens of concurrent agent worktree terminals as an interconnected topology,
//! and zoom in to interact seamlessly with any single terminal.

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

/// Minimum and maximum allowable canvas zoom scale factors.
pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 4.0;

/// A node positioned on the infinite 2D canvas representing a terminal or worktree.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CanvasNode {
    pub id: String,
    pub title: String,
    pub world_x: f32,
    pub world_y: f32,
    pub width: f32,
    pub height: f32,
    /// Connections/pipes to downstream agent nodes.
    pub connections: Vec<String>,
}

impl CanvasNode {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        world_x: f32,
        world_y: f32,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            world_x,
            world_y,
            width: 640.0,
            height: 480.0,
            connections: Vec::new(),
        }
    }

    pub fn connect_to(&mut self, target_node_id: impl Into<String>) {
        self.connections.push(target_node_id.into());
    }
}

/// Viewport camera state on the 2D infinite canvas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewportCamera {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl Default for ViewportCamera {
    fn default() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
        }
    }
}

/// Infinite workspace canvas state machine and coordinate projector.
#[derive(Clone, Debug, Default)]
pub struct InfiniteCanvas {
    pub camera: ViewportCamera,
    pub nodes: Vec<CanvasNode>,
}

impl InfiniteCanvas {
    pub fn new() -> Self {
        Self {
            camera: ViewportCamera::default(),
            nodes: Vec::new(),
        }
    }

    pub fn add_node(&mut self, node: CanvasNode) {
        self.nodes.push(node);
    }

    /// Converts screen pixel coordinates to world coordinates.
    pub fn screen_to_world(&self, screen_x: f32, screen_y: f32) -> (f32, f32) {
        let world_x = (screen_x - self.camera.pan_x) / self.camera.zoom;
        let world_y = (screen_y - self.camera.pan_y) / self.camera.zoom;
        (world_x, world_y)
    }

    /// Converts world coordinates to screen pixel coordinates.
    pub fn world_to_screen(&self, world_x: f32, world_y: f32) -> (f32, f32) {
        let screen_x = (world_x * self.camera.zoom) + self.camera.pan_x;
        let screen_y = (world_y * self.camera.zoom) + self.camera.pan_y;
        (screen_x, screen_y)
    }

    /// Zooms toward a specific pivot point on screen (like mouse cursor).
    pub fn zoom_at_screen_point(&mut self, pivot_screen_x: f32, pivot_screen_y: f32, factor: f32) {
        let (world_pivot_x, world_pivot_y) = self.screen_to_world(pivot_screen_x, pivot_screen_y);
        let new_zoom = (self.camera.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);

        // Adjust pan so pivot stays fixed on screen
        self.camera.zoom = new_zoom;
        self.camera.pan_x = pivot_screen_x - (world_pivot_x * new_zoom);
        self.camera.pan_y = pivot_screen_y - (world_pivot_y * new_zoom);
    }

    /// Pan the camera by screen delta pixels.
    pub fn pan(&mut self, delta_x: f32, delta_y: f32) {
        self.camera.pan_x += delta_x;
        self.camera.pan_y += delta_y;
    }
}
