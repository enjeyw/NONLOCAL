mod bridge;
mod code_input;
mod controller;
mod editor;
mod glow;
mod interaction_log;
mod loadout;
mod replay;
mod runtime;
use editor::Editor;
mod scenario;
mod ship_viewer;
mod sim;
mod tactical;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use sim::{Combat, Level};
use ship_viewer::Screen;

fn main() {
    if std::env::args().any(|a| a == "--ship-viewer") {
        return ship_viewer::run();
    }
    let level = if std::env::args().any(|a| a == "--custom") {
        Level::Custom(
            scenario::CUSTOM
                .as_ref()
                .expect("Invalid assets/levels/custom.toml"),
        )
    } else if std::env::args().any(|a| a == "--priority-waves") {
        Level::PriorityWaves
    } else if std::env::args().any(|a| a == "--priority") {
        Level::Priority
    } else if std::env::args().any(|a| a == "--dead-reckoning") {
        Level::DeadReckoning
    } else if std::env::args().any(|a| a == "--crossfire") {
        Level::Crossfire
    } else if std::env::args().any(|a| a == "--barrage") {
        Level::Barrage
    } else {
        Level::Interdiction
    };
    let level = if let Err(error) = level.try_plan() {
        eprintln!("{error}");
        if std::env::args().any(|a| a == "--smoke") {
            std::process::exit(1);
        }
        Level::ALL
            .into_iter()
            .find(|level| level.try_plan().is_ok())
            .expect("No valid campaign levels")
    } else {
        level
    };
    if std::env::args().any(|a| a == "--smoke") {
        let mut s = Combat::new(level);
        for _ in 0..2400 {
            s.step();
        }
        println!(
            "Encounter complete={} hull={} kills={} shots={} seconds={:.3}",
            s.complete,
            s.hull,
            s.kills,
            s.shots,
            s.now_us as f64 / 1e6
        );
        assert!(s.complete);
        assert!(
            s.runtime_error.is_none(),
            "Controller failed: {:?}",
            s.runtime_error
        );
        return;
    }
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "NONLOCAL".into(),
                resolution: (1440, 900).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_plugins(glow::ConsoleBloomPlugin)
        .insert_resource(Time::<Fixed>::from_seconds(sim::DT as f64))
        .insert_resource(Combat::initial(level, loadout::ShipClass::Kestrel))
        .init_resource::<tactical::Tracks>()
        .init_non_send_resource::<Editor>()
        .init_resource::<loadout::Hangar>()
        .init_resource::<Screen>()
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera2d, Msaa::Off, glow::settings()));
        })
        .add_systems(
            FixedUpdate,
            |mut combat: ResMut<Combat>,
             hangar: Res<loadout::Hangar>,
             screen: Res<Screen>,
             mut tracks: ResMut<tactical::Tracks>| {
                if !hangar.open && *screen == Screen::Bridge {
                    tracks.sample(&combat);
                    combat.step();
                }
            },
        )
        .add_systems(EguiPrimaryContextPass, interface)
        .run();
}
const GREEN: egui::Color32 = egui::Color32::from_rgb(166, 230, 255);
const MUTED: egui::Color32 = egui::Color32::from_rgb(142, 164, 176);
const RED: egui::Color32 = egui::Color32::from_rgb(255, 112, 86);
fn interface(
    mut contexts: EguiContexts,
    mut screen: ResMut<Screen>,
    mut bloom: Query<&mut bevy::post_process::bloom::Bloom>,
    mut title: Local<ship_viewer::Title>,
    mut exit: MessageWriter<AppExit>,
    mut sim: ResMut<Combat>,
    mut editor: NonSendMut<Editor>,
    mut hangar: ResMut<loadout::Hangar>,
    mut bridge: Local<bridge::Bridge>,
    mut tracks: ResMut<tactical::Tracks>,
    mut playback: Local<Option<replay::Playback>>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    // Keep SDR text below the bloom cutoff. The wire shader supplies the softer glow.
    let title_visible = *screen != Screen::Bridge && !hangar.open && playback.is_none();
    let mut settings = glow::settings();
    if title_visible {
        settings.intensity = 0.62;
        settings.low_frequency_boost = 0.28;
        settings.prefilter.threshold = 1.05;
        settings.prefilter.threshold_softness = 0.0;
    }
    for mut b in &mut bloom {
        if b.prefilter.threshold != settings.prefilter.threshold {
            *b = settings.clone();
        }
    }
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(8, 14, 17);
    visuals.extreme_bg_color = egui::Color32::from_rgb(8, 14, 17);
    visuals.selection.bg_fill = egui::Color32::from_rgb(40, 75, 91);
    visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(21, 32, 38);
    visuals.widgets.noninteractive.bg_stroke.color = egui::Color32::from_rgb(43, 57, 63);
    visuals.override_text_color = Some(bridge::INK);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
    ] {
        widget.corner_radius = egui::CornerRadius::ZERO;
        widget.bg_stroke = egui::Stroke::new(1_f32, bridge::LINE);
        widget.bg_fill = bridge::BAR;
    }
    ctx.set_visuals(visuals);
    if let Some(player) = playback.as_mut() {
        if !sim.complete || player.show(ctx, &sim) {
            *playback = None;
        }
        return Ok(());
    }
    if hangar.open {
        if let Some(ship) = hangar.show(ctx) {
            *screen = Screen::Loading(sim.level, ship);
        }
        return Ok(());
    }
    if *screen != Screen::Bridge {
        // Present the new hull before starting the interpreter on the next frame.
        if let Screen::Loading(level, ship) = *screen {
            let speed = sim.clock_hz;
            *sim = Combat::initial(level, ship);
            sim.clock_hz = speed;
        }
        if let Screen::Preparing { deploy } = *screen {
            sim.start_controller();
            if deploy {
                editor.deploy(&mut sim);
            }
            *screen = Screen::Entering;
        }
        if title.show(ctx, &mut screen, &sim, &mut hangar, &mut playback) {
            exit.write(AppExit::Success);
        }
        return Ok(());
    }
    egui::TopBottomPanel::bottom("commands").frame(egui::Frame::NONE.fill(bridge::BAR).inner_margin(8)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Menu").clicked() { *screen = Screen::Menu; }
            if ui.button("Loadout").clicked() { hangar.open(sim.ship); }
            let mut selected_level = sim.level;
            egui::ComboBox::from_id_salt("level_selector")
                .selected_text(selected_level.name())
                .show_ui(ui, |ui| {
                    let custom = scenario::CUSTOM.as_ref();
                    if let Err(error) = custom {
                        ui.colored_label(RED, "Custom level invalid").on_hover_text(error);
                    }
                    for level in Level::ALL.into_iter().chain(custom.ok().map(Level::Custom)) {
                        if let Err(error) = level.try_plan() {
                            ui.colored_label(RED, format!("{level:?} invalid")).on_hover_text(error);
                            continue;
                        }
                        ui.selectable_value(
                            &mut selected_level,
                            level,
                            format!(
                                "{} — {}",
                                level.name(),
                                level.cadence()
                            ),
                        );
                    }
                });
            if selected_level != sim.level {
                *screen = Screen::Loading(selected_level, sim.ship);
            }
            if ui.available_width()>700. {ui.label(egui::RichText::new(sim.level.cadence()).color(MUTED));}
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if sim.complete && ui.button(egui::RichText::new("Flight recorder").color(bridge::AMBER)).clicked() {
                    *playback = replay::Playback::open(&sim);
                }
                if ui.button("Reset encounter").clicked() {
                    let speed = sim.clock_hz;
                    *sim = Combat::with_ship(sim.level, sim.ship);
                    sim.clock_hz = speed;
                    editor.deploy(&mut sim);
                }
                if ui.add_enabled(!sim.complete, egui::Button::new(if sim.paused { "Resume ▶" } else { "Pause ⏸" }))
                    .on_hover_text("Pause the simulation while editing. Queued deployments apply when you resume.")
                    .clicked() {
                    sim.paused = !sim.paused;
                }
                if sim.paused { ui.label(egui::RichText::new("PAUSED · editor active").color(GREEN)); }

            });
        });
    });
    if bridge.show(ctx, &mut sim, &mut editor, &mut tracks) {
        *playback = replay::Playback::open(&sim);
    }
    Ok(())
}
