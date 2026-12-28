use crate::bridge::{INK, LINE};
use crate::{GREEN, MUTED, RED, sim::Combat};
use bevy::prelude::Vec2;
use bevy_egui::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke};
use std::f32::consts::{FRAC_PI_2, TAU};

// World +Y is north. Screen +Y points down. `up` is a world-space angle.
fn orient(p: Vec2, up: f32) -> egui::Vec2 {
    let forward = Vec2::new(up.cos(), up.sin());
    let right = Vec2::new(up.sin(), -up.cos());
    egui::vec2(p.dot(right), -p.dot(forward))
}
fn direction(angle: f32) -> Vec2 {
    Vec2::new(angle.cos(), angle.sin())
}

struct Layers {
    labels: bool,
    vectors: bool,
    history: bool,
    weapons: bool,
    debug: bool,
}
impl Default for Layers {
    fn default() -> Self {
        Self {
            labels: true,
            vectors: true,
            history: true,
            weapons: true,
            debug: true,
        }
    }
}
#[derive(Default, bevy::prelude::Resource)]
pub struct Tracks {
    pub selected: Option<u32>,
    pub clicked: bool,
    range: Option<f32>,
    layers: Layers,
    last: Option<u64>,
    paths: std::collections::HashMap<u32, std::collections::VecDeque<Vec2>>,
}
impl Tracks {
    fn select(&mut self, id: u32) {
        self.selected = Some(id);
        self.clicked = true;
    }
    pub fn sync(&mut self, sim: &Combat) {
        if self.last.is_some_and(|t| t > sim.tick) {
            self.last = None;
            self.paths.clear();
            self.selected = None;
        }
        self.selected = self
            .selected
            .filter(|id| sim.contacts.iter().any(|c| c.id == *id));
    }
    pub fn reconstruct(&mut self, encounter: &Combat, time: u64) -> Combat {
        // Rebuild from recorded boundaries, independent of scrub direction and speed.
        self.paths.clear();
        self.last = None;
        let world = encounter.replay_with_history(time, |w| self.push_positions(w));
        self.sync(&world);
        world
    }
    pub fn sample(&mut self, sim: &Combat) {
        self.sync(sim);
        if self.last == Some(sim.tick) || sim.paused || sim.complete {
            return;
        }
        self.last = Some(sim.tick);
        self.push_positions(sim);
    }
    fn push_positions(&mut self, sim: &Combat) {
        self.paths
            .retain(|id, _| sim.contacts.iter().any(|c| c.id == *id));
        for c in &sim.contacts {
            let path = self.paths.entry(c.id).or_default();
            path.push_front(c.pos);
            path.truncate(120);
        }
    }
}
pub fn impact(c: &crate::sim::Contact) -> f32 {
    let closing = -c.vel.dot(c.pos.normalize_or_zero());
    if closing > 0. {
        (c.pos.length() - crate::sim::IMPACT_RADIUS).max(0.) / closing
    } else {
        f32::INFINITY
    }
}
fn bin(eta: f32) -> Option<usize> {
    (eta <= 20.).then(|| ((eta * 2.).ceil() as usize).saturating_sub(1))
}
fn histogram(ui: &egui::Ui, rect: Rect, sim: &Combat, tracks: &mut Tracks, range: f32) {
    let p = ui.painter_at(rect.expand2(egui::vec2(0., 27.)));
    let x = rect.right() - 34.;
    let step = rect.height() / 40.;
    let mut bins: [Vec<_>; 40] = std::array::from_fn(|_| Vec::new());
    for c in sim.contacts.iter().filter(|c| c.pos.length() <= range) {
        if let Some(i) = bin(impact(c)) {
            bins[i].push(c);
        }
    }
    let pitch = (step * 1.32)
        .min(14.)
        .min(42. / bins.iter().map(Vec::len).max().unwrap_or(1).max(1) as f32);
    p.text(
        rect.right_top() - egui::vec2(3., 16.),
        Align2::RIGHT_CENTER,
        "IMPACT",
        FontId::monospace(11.),
        INK,
    );
    for i in 0..=40 {
        let y = rect.bottom() - i as f32 * step;
        let major = i % 10 == 0;
        p.line_segment(
            [
                egui::pos2(x, y),
                egui::pos2(x + if major { 6. } else { 3. }, y),
            ],
            (1., if major { MUTED } else { LINE }),
        );
        if major {
            p.text(
                egui::pos2(x + 9., y),
                Align2::LEFT_CENTER,
                format!("{}s", i / 2),
                FontId::monospace(10.),
                MUTED,
            );
        }
        if i == 40 {
            break;
        }
        bins[i].sort_by(|a, b| impact(a).total_cmp(&impact(b)));
        for (j, c) in bins[i].iter().enumerate() {
            let cell = Rect::from_min_size(
                egui::pos2(x - (j + 1) as f32 * pitch, y - step),
                egui::vec2(pitch, step),
            );
            let hit = ui.interact(cell, ui.id().with(("eta", c.id)), egui::Sense::click());
            if hit.clicked() {
                tracks.select(c.id);
            }
            let color = RED;
            let selected = tracks.selected == Some(c.id);
            p.rect_filled(
                cell.shrink(0.6),
                0.,
                if selected {
                    color.gamma_multiply(0.4)
                } else {
                    color
                },
            );
            if hit.hovered() || selected {
                p.rect_stroke(cell, 0., (1.4, GREEN), egui::StrokeKind::Inside);
            }
            hit.on_hover_text(format!("M{:02}  ·  {:.2} s to impact", c.id, impact(c)));
        }
    }
    if let Some(c) = sim.contacts.iter().find(|c| Some(c.id) == tracks.selected) {
        p.text(
            rect.right_bottom() + egui::vec2(-4., 15.),
            Align2::RIGHT_CENTER,
            format!("M{:02} {:.1}s", c.id, impact(c)),
            FontId::monospace(11.),
            RED,
        );
    }
}
pub fn scope(
    ui: &mut egui::Ui,
    sim: &Combat,
    tracks: &mut Tracks,
    observed: Option<&Combat>,
) -> bool {
    picture(ui, sim, observed, Some(tracks))
}
fn picture(
    ui: &mut egui::Ui,
    sim: &Combat,
    observed: Option<&Combat>,
    mut tracks: Option<&mut Tracks>,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
    let mut close = rect;
    let mut range = sim.ship.spec().optics;
    if let Some(t) = tracks.as_deref_mut() {
        t.clicked = false;
        close = rect.shrink2(egui::vec2(54., 4.));
        let heading = (90. - sim.ship_heading.to_degrees()).rem_euclid(360.);
        let mut controls = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
            rect.min + egui::vec2(12., 8.),
            egui::vec2(94., 60.),
        )));
        controls.label(
            egui::RichText::new(format!("HDG {heading:03.0}°"))
                .monospace()
                .color(MUTED),
        );
        egui::ComboBox::from_id_salt("scale")
            .width(84.)
            .selected_text(format!("{:.0} m", t.range.unwrap_or(range)))
            .show_ui(&mut controls, |ui| {
                ui.selectable_value(&mut t.range, None, format!("Optical · {range:.0} m"));
                for r in [800., 1200., 2000.] {
                    ui.selectable_value(&mut t.range, Some(r), format!("{r:.0} m"));
                }
            });
        range = t.range.unwrap_or(range);
        let mut layers = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
            rect.right_bottom() - egui::vec2(82., 34.),
            egui::vec2(78., 30.),
        )));
        layers.menu_button("Layers", |ui| {
            let l = &mut t.layers;
            ui.checkbox(&mut l.labels, "Track IDs");
            ui.checkbox(&mut l.vectors, "1.5 s projection");
            ui.checkbox(&mut l.history, "6 s history");
            ui.checkbox(&mut l.weapons, "Laser · 780 m");
            ui.checkbox(&mut l.debug, "Debug markers");
        });
        histogram(
            ui,
            Rect::from_min_max(
                egui::pos2(rect.right() - 80., rect.top() + 60.),
                rect.right_bottom() - egui::vec2(6., 66.),
            ),
            sim,
            t,
            range,
        );
    }
    draw(
        ui,
        close,
        sim,
        range,
        sim.ship_heading,
        false,
        observed,
        tracks.as_deref_mut(),
    );
    let painter = ui.painter_at(rect);
    // A circular inset fits in the unused corner outside the bearing scale.
    let size = (close.width().min(close.height()) * 0.215).clamp(72., 155.);
    let overview = Rect::from_min_size(
        egui::pos2(rect.left() + 6., rect.bottom() - size - 16.),
        egui::vec2(size, size),
    );

    painter.text(
        overview.center_bottom(),
        Align2::CENTER_TOP,
        "N ↑ / 2 km",
        FontId::monospace(10.0),
        MUTED,
    );
    draw(
        ui,
        overview,
        sim,
        2000.,
        FRAC_PI_2,
        true,
        observed,
        tracks.as_deref_mut(),
    );
    if sim.complete {
        let center = close.center();
        painter.rect_filled(
            Rect::from_center_size(center, egui::vec2(320.0, 80.0)),
            4.0,
            Color32::from_rgb(8, 22, 28),
        );
        let (title, color) = (sim.outcome(), if sim.hull > 0.0 { GREEN } else { RED });
        painter.text(
            center - egui::vec2(0., 16.),
            Align2::CENTER_CENTER,
            title,
            FontId::monospace(16.),
            color,
        );
        let button = egui::Button::new(
            egui::RichText::new("Open flight recorder").color(crate::bridge::AMBER),
        );
        return ui
            .put(
                Rect::from_center_size(center + egui::vec2(0., 14.), egui::vec2(175., 26.)),
                button,
            )
            .clicked();
    }
    false
}
fn draw(
    ui: &egui::Ui,
    rect: Rect,
    sim: &Combat,
    range: f32,
    up: f32,
    overview: bool,
    observed: Option<&Combat>,
    mut tracks: Option<&mut Tracks>,
) {
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let radius = (rect.width().min(rect.height()) * 0.5 - 22.0).max(10.0);
    let project = |p: Vec2| center + orient(p, up) * (radius / range);
    let debug_color = crate::bridge::VIOLET;
    if tracks.as_ref().is_none_or(|t| t.layers.debug) {
        for (id, marker) in &sim.markers {
            let direction = direction(marker.world_heading);
            let end = project(direction * marker.distance.unwrap_or(range).min(range));
            if let Some(distance) = marker.distance {
                let size = if overview { 3.0 } else { 5.0 };
                painter.line_segment(
                    [end - egui::vec2(size, size), end + egui::vec2(size, size)],
                    Stroke::new(1.5_f32, debug_color),
                );
                painter.line_segment(
                    [end + egui::vec2(-size, size), end + egui::vec2(size, -size)],
                    Stroke::new(1.5_f32, debug_color),
                );
                if !overview {
                    painter.text(
                        end + egui::vec2(8.0, 5.0),
                        Align2::LEFT_TOP,
                        format!("{}{}", id, if distance > range { " >" } else { "" }),
                        FontId::monospace(10.0),
                        debug_color,
                    );
                }
            } else {
                // A dashed ray distinguishes an annotation from a weapon or contact vector.
                for segment in (0..32).step_by(2) {
                    painter.line_segment(
                        [
                            center.lerp(end, segment as f32 / 32.0),
                            center.lerp(end, (segment + 1) as f32 / 32.0),
                        ],
                        Stroke::new(1.0_f32, debug_color),
                    );
                }
                if !overview {
                    painter.text(
                        center.lerp(end, 0.85),
                        Align2::LEFT_BOTTOM,
                        id,
                        FontId::monospace(10.0),
                        debug_color,
                    );
                }
            }
        }
    }
    let grid = LINE;
    for i in 1..=4 {
        let r = radius * i as f32 / 4.0;
        painter.circle_stroke(center, r, Stroke::new(1.0_f32, grid));
        if !overview {
            painter.text(
                center + egui::vec2(5.0, -r + 3.0),
                Align2::LEFT_TOP,
                format!("{:.0}m", range * i as f32 / 4.0),
                FontId::monospace(10.0),
                MUTED,
            );
        }
    }
    for i in 0..4 {
        let a = i as f32 * TAU / 4.0;
        painter.line_segment(
            [center, center + orient(direction(a), up) * radius],
            Stroke::new(0.5_f32, grid),
        );
    }
    if tracks.is_some() && !overview {
        for deg in (0..360).step_by(2) {
            let dir = orient(direction(up - (deg as f32).to_radians()), up);
            let major = deg % 30 == 0;
            painter.line_segment(
                [
                    center + dir * (radius + 2.),
                    center
                        + dir
                            * (radius
                                + if major {
                                    10.
                                } else if deg % 10 == 0 {
                                    7.
                                } else {
                                    4.
                                }),
                ],
                (1., if major { MUTED } else { grid }),
            );
            if major {
                painter.text(
                    center + dir * (radius + 18.),
                    Align2::CENTER_CENTER,
                    format!("{deg:03}°"),
                    FontId::monospace(10.),
                    MUTED,
                );
            }
        }
    } else if tracks.is_none() {
        for (label, angle) in [
            ("N", FRAC_PI_2),
            ("E", 0.0),
            ("S", -FRAC_PI_2),
            ("W", std::f32::consts::PI),
        ] {
            painter.text(
                center + orient(direction(angle), up) * (radius + 12.0),
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(11.0),
                if label == "N" { GREEN } else { MUTED },
            );
        }
    }
    if overview {
        let coverage = tracks
            .as_ref()
            .and_then(|t| t.range)
            .unwrap_or(sim.ship.spec().optics);
        painter.circle_stroke(center, radius * coverage / range, (1., MUTED));
    } else if tracks.as_ref().is_none_or(|t| t.layers.weapons) {
        let r = radius * 780_f32.min(range) / range;
        let path: Vec<_> = (0..=180)
            .map(|i| center + orient(direction(TAU * i as f32 / 180.), up) * r)
            .collect();
        painter.extend(egui::Shape::dashed_line(
            &path,
            (1., GREEN.gamma_multiply(0.5)),
            7.,
            6.,
        ));
        if tracks.is_some() {
            for angle in std::iter::once(sim.turret).chain(sim.extra_bays.iter().map(|b| b.heading))
            {
                painter.extend(egui::Shape::dashed_line(
                    &[center, center + orient(direction(angle), up) * r],
                    (1., GREEN),
                    5.,
                    4.,
                ));
            }
        }
    }
    if let Some(old) = observed {
        let amber = crate::bridge::AMBER;
        for contact in &old.contacts {
            if contact.pos.length() > old.ship.spec().optics || contact.pos.length() > range {
                continue;
            }
            let point = project(contact.pos);
            painter.circle_stroke(
                point,
                if overview { 4.0 } else { 9.0 },
                Stroke::new(1.0_f32, amber),
            );
            if let Some(now) = sim.contacts.iter().find(|c| c.id == contact.id) {
                painter.line_segment(
                    [point, project(now.pos)],
                    Stroke::new(1.0_f32, amber.gamma_multiply(0.65)),
                );
            }
        }
        painter.line_segment(
            [center, project(direction(old.turret) * range * 0.13)],
            Stroke::new(1.0_f32, amber),
        );
    }
    let mut contacts: Vec<_> = sim.contacts.iter().collect();
    let selected = tracks.as_ref().and_then(|t| t.selected);
    contacts.sort_by(|a, b| {
        (Some(b.id) == selected)
            .cmp(&(Some(a.id) == selected))
            .then_with(|| impact(a).total_cmp(&impact(b)))
    });
    let mut occupied = vec![Rect::from_center_size(center, egui::vec2(30., 30.))];
    for c in &contacts {
        occupied.push(Rect::from_center_size(project(c.pos), egui::vec2(18., 18.)));
    }
    for i in 1..=4 {
        occupied.push(Rect::from_min_size(
            center + egui::vec2(4., -radius * i as f32 / 4.),
            egui::vec2(45., 15.),
        ));
    }
    for i in 0..12 {
        occupied.push(Rect::from_center_size(
            center + orient(direction(up - i as f32 * TAU / 12.), up) * (radius + 18.),
            egui::vec2(32., 15.),
        ));
    }
    let mut marks = Vec::new();
    for c in contacts {
        let distance = c.pos.length();
        if distance > range && tracks.is_some() {
            continue;
        }
        let point = project(c.pos.clamp_length_max(range));
        let eta = impact(c);
        let color = RED;
        if let Some(t) = tracks.as_deref_mut() {
            let hit = ui.interact(
                Rect::from_center_size(point, egui::vec2(22., 22.)),
                ui.id().with(("track", c.id, overview)),
                egui::Sense::click(),
            );
            if hit.clicked() {
                t.select(c.id);
            }
            let active = t.selected == Some(c.id);
            let hover = hit.hovered();
            hit.on_hover_text(format!(
                "M{:02}   {:.0} m   {:.2} s to impact",
                c.id, distance, eta
            ));
            if overview {
                painter.circle_filled(point, 2., color);
                if active {
                    painter.circle_stroke(point, 4., (1., GREEN));
                }
                continue;
            }
            let mut velocity = c.vel;
            if let Some(path) = t.paths.get(&c.id) {
                if let Some(old) = path.get(1) {
                    let age = (sim.now_us % 50_000) as f32 / 50_000.;
                    let past = if age == 0. {
                        *old
                    } else {
                        path.get(2).map_or(*old, |older| older.lerp(*old, age))
                    };
                    velocity = (c.pos - past) / (2. * crate::sim::DT);
                }
                if t.layers.history {
                    let mut last = point;
                    for (i, pos) in path.iter().enumerate().skip(3).step_by(4) {
                        if pos.length() > range {
                            break;
                        }
                        let next = project(*pos);
                        painter.line_segment(
                            [last, next],
                            (1.4, color.gamma_multiply(0.63 * (1. - i as f32 / 124.))),
                        );
                        last = next;
                    }
                }
            }
            if t.layers.vectors {
                painter.line_segment(
                    [
                        point,
                        project((c.pos + velocity * 1.5).clamp_length_max(range)),
                    ],
                    (1.6, color),
                );
            }
            let d = egui::vec2(5., 0.);
            let v = egui::vec2(0., 6.);
            marks.push(egui::Shape::convex_polygon(
                vec![point - v, point + d, point + v, point - d],
                if eta <= 10. {
                    color
                } else {
                    Color32::from_rgb(8, 14, 17)
                },
                (if hover { 2.5 } else { 1.5 }, color),
            ));
            if active {
                for x in [-1., 1.] {
                    for y in [-1., 1.] {
                        let corner = point + egui::vec2(x, y) * 12.;
                        marks.push(egui::Shape::line(
                            vec![
                                corner - egui::vec2(x * 7., 0.),
                                corner,
                                corner - egui::vec2(0., y * 7.),
                            ],
                            (1.6, GREEN),
                        ));
                    }
                }
            }
            if !active && !t.layers.labels {
                continue;
            }
        } else {
            if distance > range {
                let outward = orient(c.pos.normalize_or_zero(), up);
                let side = egui::vec2(-outward.y, outward.x);
                painter.add(egui::Shape::line(
                    vec![
                        point - outward * 7. + side * 4.,
                        point,
                        point - outward * 7. - side * 4.,
                    ],
                    (1.5, RED),
                ));
            } else {
                painter.circle_stroke(point, if overview { 3. } else { 5. }, (1.5, RED));
                painter.line_segment(
                    [
                        point,
                        project((c.pos + c.vel * 1.5).clamp_length_max(range)),
                    ],
                    (1., RED),
                );
            }
            if overview {
                continue;
            }
        }
        let label = if tracks.is_none() {
            format!("M{:02} / {:.0}m", c.id, distance)
        } else if eta <= 10. {
            format!("M{:02}  {eta:.1}s", c.id)
        } else {
            format!("M{:02}", c.id)
        };
        let font = FontId::monospace(12.);
        let galley = painter.layout_no_wrap(label, font, color);
        let size = galley.size() + egui::vec2(4., 2.);
        let w = size.x;
        for (dx, dy) in [
            (16., -8.),
            (-16. - w, -8.),
            (16., 6.),
            (-16. - w, 6.),
            (-w / 2., -31.),
            (-w / 2., 15.),
        ] {
            let r = Rect::from_min_size(point + egui::vec2(dx, dy), size);
            if !rect.contains_rect(r) || occupied.iter().any(|b| b.intersects(r)) {
                continue;
            }
            occupied.push(r);
            marks.push(egui::Shape::rect_filled(r, 0., ui.visuals().panel_fill));
            marks.push(egui::Shape::galley(
                r.min + egui::vec2(2., 1.),
                galley,
                color,
            ));
            break;
        }
    }
    painter.extend(marks);
    for (end, tick, hit) in sim
        .beam
        .into_iter()
        .chain(sim.extra_bays.iter().filter_map(|bay| bay.beam))
    {
        if sim.tick - tick < 3 {
            let end = if end.length() > range {
                end.normalize() * range
            } else {
                end
            };
            painter.line_segment(
                [center, project(end)],
                Stroke::new(
                    1.5_f32,
                    if hit {
                        crate::bridge::MINT
                    } else {
                        crate::bridge::AMBER
                    },
                ),
            );
        }
    }
    let forward = orient(direction(sim.ship_heading), up);
    let right = egui::vec2(-forward.y, forward.x);
    let size = if overview { 6.0 } else { 9.0 };
    let vertices: Vec<Pos2> = vec![
        center + forward * size,
        center - forward * size * 0.7 + right * size * 0.6,
        center - forward * size * 0.7 - right * size * 0.6,
    ];
    painter.add(egui::Shape::convex_polygon(
        vertices,
        INK,
        Stroke::new(1.5_f32, GREEN),
    ));
    if tracks.is_some() {
        return;
    }
    for bay in &sim.extra_bays {
        painter.line_segment(
            [
                center,
                center + orient(direction(bay.heading), up) * if overview { 12.0 } else { 30.0 },
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(130, 198, 255)),
        );
    }
    // The shorter bearing line follows the turret, not the hull or the view.
    painter.line_segment(
        [
            center,
            center + orient(direction(sim.turret), up) * if overview { 12.0 } else { 30.0 },
        ],
        Stroke::new(1.5_f32, GREEN),
    );
    if !overview {
        painter.text(
            center + egui::vec2(12.0, 17.0),
            Align2::LEFT_TOP,
            sim.ship.spec().name,
            FontId::monospace(11.0),
            GREEN,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn impact_bins_use_half_seconds_and_include_the_upper_limit() {
        assert_eq!(bin(0.), Some(0));
        assert_eq!(bin(0.5), Some(0));
        assert_eq!(bin(0.501), Some(1));
        assert_eq!(bin(10.), Some(19));
        assert_eq!(bin(20.), Some(39));
        assert_eq!(bin(20.001), None);
        assert_eq!(bin(f32::INFINITY), None);
    }
    #[test]
    fn heading_up_keeps_bow_at_top() {
        for heading in [0.0, FRAC_PI_2, 1.2, 3.0] {
            let p = orient(direction(heading), heading);
            assert!(p.x.abs() < 0.00001 && (p.y + 1.0).abs() < 0.00001);
        }
    }
    #[test]
    fn impact_uses_radial_motion_and_hull_radius() {
        let sim = Combat::default();
        let mut c = sim.contacts[0].clone();
        c.pos = Vec2::new(235., 0.);
        c.vel = Vec2::new(-50., 80.);
        assert!((impact(&c) - 4.).abs() < 1e-5);
        c.vel = Vec2::Y;
        assert!(impact(&c).is_infinite());
    }
    #[test]
    fn history_stops_when_paused_and_resets_between_encounters() {
        let mut sim = Combat::default();
        let mut tracks = Tracks::default();
        let id = sim.contacts[0].id;
        tracks.sample(&sim);
        sim.tick = 1;
        tracks.sample(&sim);
        tracks.selected = Some(id);
        sim.paused = true;
        tracks.sample(&sim);
        assert_eq!(tracks.paths[&id].len(), 2);
        sim.tick = 0;
        tracks.sync(&sim);
        assert!(tracks.paths.is_empty() && tracks.selected.is_none());
    }
    #[test]
    fn replay_seek_restores_bridge_history() {
        let mut sim = Combat::default();
        sim.pending = Some(crate::controller::compile("x = 42\nsleep(60)").unwrap());
        let mut live = Tracks::default();
        for _ in 0..10 {
            live.sample(&sim);
            sim.step();
        }
        let time = sim.now_us;
        let log = |w: &Combat| {
            w.logs
                .iter()
                .map(|entry| (entry.time_us, entry.message.clone()))
                .collect::<Vec<_>>()
        };
        let feed = log(&sim);
        let cpu = (sim.clock_hz, sim.cycles);
        sim.clock_hz = 1000;
        for _ in 0..50 {
            sim.step();
        }
        let mut replay = Tracks::default();
        for t in [sim.now_us, 0, sim.now_us] {
            replay.reconstruct(&sim, t);
            let view = replay.reconstruct(&sim, time);
            assert!(!live.paths.is_empty());
            assert_eq!(live.paths, replay.paths);
            assert_eq!(log(&view), feed);
            assert_eq!((view.clock_hz, view.cycles), cpu);
            assert!(
                view.variable_values
                    .values()
                    .any(|(v, at)| v.name == "x" && v.display == "42" && *at <= time)
            );
        }
    }
    #[test]
    fn north_up_preserves_world_directions() {
        let north = orient(Vec2::Y, FRAC_PI_2);
        let east = orient(Vec2::X, FRAC_PI_2);
        assert!(north.x.abs() < 0.00001 && north.y < 0.0);
        assert!(east.x > 0.0 && east.y.abs() < 0.00001);
    }
}
