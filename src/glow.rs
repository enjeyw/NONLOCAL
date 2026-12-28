//! Render egui before Bevy's bloom pass so the whole console receives the effect.
use bevy::{
    core_pipeline::core_2d::graph::{Core2d, Node2d},
    post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter},
    prelude::*,
    render::{RenderApp, render_graph::RenderGraph},
};
use bevy_egui::render::graph::NodeEgui;

pub struct ConsoleBloomPlugin;

impl Plugin for ConsoleBloomPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let mut graph = render_app.world_mut().resource_mut::<RenderGraph>();
        let graph = graph.get_sub_graph_mut(Core2d).expect("2D render graph");
        // egui normally draws after post-processing. Keep its EndMainPass dependency,
        // but move its output ahead of bloom and tonemapping instead.
        graph
            .remove_node_edge(Node2d::EndMainPassPostProcessing, NodeEgui::EguiPass)
            .expect("egui post-processing edge");
        graph.add_node_edge(NodeEgui::EguiPass, Node2d::Bloom);
    }
}

pub fn settings() -> Bloom {
    Bloom {
        intensity: 0.2,
        low_frequency_boost: 0.2,
        high_pass_frequency: 0.8,
        prefilter: BloomPrefilter {
            threshold: 0.12,
            threshold_softness: 0.4,
        },
        composite_mode: BloomCompositeMode::Additive,
        max_mip_dimension: 1024,
        ..Bloom::default()
    }
}
