use crate::{GREEN, MUTED};
use bevy::prelude::Resource;
use bevy_egui::egui::{self, Align2, Color32, FontId, RichText, Stroke};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShipClass {
    #[default]
    Needle,
    Kestrel,
    Bastion,
}
pub struct ShipSpec {
    pub name: &'static str,
    pub role: &'static str,
    pub description: &'static str,
    pub bays: usize,
    pub optics: f32,
    pub power_mw: f64,
    pub length: u32,
}
impl ShipClass {
    pub const ALL: [Self; 3] = [Self::Needle, Self::Kestrel, Self::Bastion];
    pub fn spec(self) -> ShipSpec {
        match self {
            Self::Needle => ShipSpec {
                name: "NEEDLE",
                role: "01 / PICKET CORVETTE",
                description: "See first. Act precisely. Long-range optics on a lean, single-weapon hull.",
                bays: 1,
                optics: 1400.0,
                power_mw: 8.5,
                length: 64,
            },
            Self::Kestrel => ShipSpec {
                name: "KESTREL",
                role: "02 / PATROL FRIGATE",
                description: "One ventral turret and a spare dorsal mount. Balanced tracking and power.",
                bays: 1,
                optics: 1000.0,
                power_mw: 11.5,
                length: 96,
            },
            Self::Bastion => ShipSpec {
                name: "BASTION",
                role: "03 / DEFENCE MONITOR",
                description: "Hold the line. Three weapon bays and a powerful reactor; contacts resolve at close range.",
                bays: 3,
                optics: 650.0,
                power_mw: 16.5,
                length: 128,
            },
        }
    }
}
#[derive(Resource)]
pub struct Hangar {
    pub open: bool,
    selected: ShipClass,
}
impl Default for Hangar {
    fn default() -> Self {
        Self {
            open: false,
            selected: ShipClass::Needle,
        }
    }
}
impl Hangar {
    pub fn open(&mut self, ship: ShipClass) {
        self.selected = ship;
        self.open = true;
    }
    pub fn show(&mut self, ctx: &egui::Context) -> Option<ShipClass> {
        let mut launch = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.heading(RichText::new("FLEET YARD / HULL SELECTION").color(GREEN));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Back").clicked() { self.open = false; }
                    ui.label(RichText::new("SIMULATION HELD").monospace().color(MUTED));
                });
            });
            ui.label(RichText::new("Three hulls. One controller. Choose your operating envelope.").color(MUTED));
            ui.add_space(18.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.columns(3, |columns| {
                    for (ui, ship) in columns.iter_mut().zip(ShipClass::ALL) {
                        let spec = ship.spec();
                        let selected = self.selected == ship;
                        egui::Frame::new().fill(Color32::from_rgb(8, 24, 34)).stroke(Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { GREEN } else { Color32::from_rgb(35, 65, 78) })).inner_margin(16.0).show(ui, |ui| {
                            ui.label(RichText::new(spec.role).monospace().size(11.0).color(MUTED));
                            ui.heading(RichText::new(spec.name).size(28.0).color(if selected { GREEN } else { Color32::from_rgb(170, 209, 228) }));
                            let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 290.0), egui::Sense::click());
                            blueprint(ui, rect, ship);
                            if response.clicked() { self.selected = ship; }
                            ui.add_space(8.0);
                            ui.label(RichText::new(spec.description).size(13.0));
                            ui.add_space(12.0);
                            for (label, value, fraction) in [
                                ("WEAPON BAYS", format!("{} × pulse laser", spec.bays), spec.bays as f32 / 3.0),
                                ("OPTICAL TRACKER", format!("{:.0} m", spec.optics), spec.optics / 1400.0),
                                ("REACTOR OUTPUT", format!("{:.1} MW", spec.power_mw), (spec.power_mw / 16.5) as f32),
                            ] {
                                ui.horizontal(|ui| { ui.label(RichText::new(label).size(10.0).color(MUTED)); ui.label(RichText::new(value).monospace().size(12.0).color(GREEN)); });
                                ui.add(egui::ProgressBar::new(fraction).desired_height(3.0).fill(Color32::from_rgb(61, 135, 151)));
                                ui.add_space(8.0);
                            }
                            ui.label(RichText::new(format!("Shared capacitor: {:.0} MJ  ·  {:.0} MJ per shot", crate::sim::CAPACITY_MJ, crate::sim::SHOT_MJ)).size(11.0).color(MUTED));
                            ui.label(RichText::new(format!("{:.2} s to recharge one shot", crate::sim::SHOT_MJ / spec.power_mw)).size(11.0).color(MUTED));
                            ui.add_space(12.0);
                            if ui.add_sized([ui.available_width(), 32.0], egui::Button::new(if selected { "SELECTED" } else { "Select hull" })).clicked() { self.selected = ship; }
                        });
                    }
                });
                ui.add_space(16.0);
                egui::Frame::new().fill(Color32::from_rgb(12, 29, 35)).inner_margin(16.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_sized([230.0, 40.0], egui::Button::new(RichText::new(format!("Launch {} →", self.selected.spec().name)).color(GREEN))).clicked() {
                            launch = Some(self.selected);
                            self.open = false;
                        }
                        ui.vertical(|ui| {
                            ui.label("Launch starts a new encounter and deploys your current draft. Your text is kept.");
                            ui.label(RichText::new("All lasers: 780 m range. All bays draw energy from the same capacitor.").color(MUTED));
                            ui.label(RichText::new("Python: ship.weapons.bays[0]   ·   pulse_laser = bay_1").monospace().size(11.0).color(GREEN));
                        });
                    });
                });
            });
        });
        launch
    }
}
pub(crate) fn blueprint(ui: &egui::Ui, rect: egui::Rect, ship: ShipClass) {
    let p = ui.painter_at(rect);
    // Separate the silhouette, structure, equipment, and drafting guides.
    let ink = Color32::from_rgb(65, 91, 104);
    let structure = Color32::from_rgb(35, 58, 71);
    let equipment = Color32::from_rgb(112, 225, 185);
    let grid = Color32::from_rgb(12, 28, 38);
    for x in (0..rect.width() as i32).step_by(18) {
        p.line_segment(
            [
                rect.min + egui::vec2(x as f32, 0.0),
                egui::pos2(rect.left() + x as f32, rect.bottom()),
            ],
            Stroke::new(0.5_f32, grid),
        );
    }
    for y in (0..rect.height() as i32).step_by(18) {
        p.line_segment(
            [
                rect.min + egui::vec2(0.0, y as f32),
                egui::pos2(rect.right(), rect.top() + y as f32),
            ],
            Stroke::new(0.5_f32, grid),
        );
    }
    let c = rect.center();
    let scale = (rect.width() / 260.0).min(1.0);
    let at = |x: f32, y: f32| c + egui::vec2(x, y) * scale;
    let line = |a: (f32, f32), b: (f32, f32), width: f32, color| {
        p.line_segment([at(a.0, a.1), at(b.0, b.1)], Stroke::new(if color == equipment { width } else { width * 0.7 }, color));
    };
    let panel = |x: f32, y: f32, w: f32, h: f32, width: f32, color| {
        let bounds = egui::Rect::from_center_size(at(x, y), egui::vec2(w, h) * scale);
        if color == equipment {
            p.rect_filled(bounds, 0.0, Color32::from_rgb(15, 43, 43));
        }
        p.rect_stroke(bounds, 0.0,
            Stroke::new(if color == equipment { width } else { width * 0.7 }, color), egui::StrokeKind::Inside);
    };
    let outline = |vertices: &[(f32, f32)]| {
        let mut points: Vec<_> = vertices.iter().map(|&(x, y)| at(x, y)).collect();
        points.push(points[0]);
        p.add(egui::Shape::line(points, Stroke::new(0.85_f32, ink)));
    };
    let tank = |x: f32, y: f32, w: f32, h: f32| {
        p.rect_stroke(egui::Rect::from_center_size(at(x, y), egui::vec2(w, h) * scale),
            (w * scale * 0.45) as u8, Stroke::new(0.7_f32, ink), egui::StrokeKind::Inside);
        for offset in [-h * 0.28, h * 0.28] {
            line((x - w * 0.48, y + offset), (x + w * 0.48, y + offset), 0.55, structure);
        }
        line((x - w * 0.25, y - h * 0.35), (x - w * 0.25, y + h * 0.35), 0.4, structure);
    };
    let radiator = |x: f32, y: f32, w: f32, h: f32| {
        panel(x, y, w, h, 0.9, ink);
        panel(x, y, w - 4.0, h - 4.0, 0.4, structure);
        for i in 1..8 {
            let ry = y - h * 0.5 + h * i as f32 / 8.0;
            line((x - w * 0.5 + 2.0, ry), (x + w * 0.5 - 2.0, ry), 0.5, structure);
        }
        line((x, y - h * 0.5), (x, y + h * 0.5), 0.5, structure);
    };
    // Open structural spine, with visible diagonal bracing between modules.
    let spine = match ship { ShipClass::Needle => 12.0, ShipClass::Kestrel => 18.0, ShipClass::Bastion => 24.0 };
    panel(0.0, 0.0, spine * 2.0, 186.0, 0.9, ink);
    for y in (-88..88).step_by(16) {
        let y = y as f32;
        line((-spine, y), (spine, y + 16.0), 0.5, structure);
        line((spine, y), (-spine, y + 16.0), 0.5, structure);
        line((-spine, y), (spine, y), 0.65, structure);
    }
    match ship {
        ShipClass::Needle => {
            // A small instrument bus on a long tank-and-truss assembly.
            outline(&[(-17., -110.), (17., -110.), (21., -104.), (21., -78.), (-21., -78.), (-21., -104.)]);
            panel(0., -94., 30., 20., 0.5, structure);
            tank(0., -20., 32., 65.);
            line((-12., 34.), (-62., 34.), 1.0, ink);
            line((12., 34.), (62., 34.), 1.0, ink);
            radiator(-49., 34., 30., 43.);
            radiator(49., 34., 30., 43.);
            panel(0., 70., 32., 22., 1.3, ink);
        }
        ShipClass::Kestrel => {
            // Twin propellant pods and outboard weapon platforms.
            outline(&[(-25., -108.), (25., -108.), (29., -102.), (29., -74.), (-29., -74.), (-29., -102.)]);
            panel(0., -90., 44., 22., 0.5, structure);
            panel(0., -52., 116., 14., 1.1, ink);
            for x in [-43., 43.] {
                tank(x, -7., 28., 66.);
                panel(x, -53., 30., 24., 1.2, ink);
                line((x, 26.), (x, 70.), 0.8, ink);
                radiator(x, 53., 35., 34.);
            }
            panel(0., 80., 66., 19., 1.4, ink);
        }
        ShipClass::Bastion => {
            // A broad machinery raft with three separate armoured weapon modules.
            outline(&[(-35., -109.), (35., -109.), (35., -76.), (25., -76.), (25., -65.), (-25., -65.), (-25., -76.), (-35., -76.)]);
            panel(0., -91., 58., 24., 0.55, structure);
            panel(0., -40., 133., 16., 1.3, ink);
            for x in [-54., 54.] {
                panel(x, -40., 32., 36., 1.4, ink);
                tank(x, 8., 30., 43.);
                radiator(x, 53., 42., 35.);
                line((x, 29.), (x, 36.), 1.0, ink);
            }
            panel(0., 78., 105., 24., 1.5, ink);
            for x in [-36., -12., 12., 36.] { panel(x, 78., 16., 15., 0.55, structure); }
        }
    }
    // Reactor and capacitor at the aft end of the spine.
    panel(0., 50., spine * 1.7, 25., 1.5, equipment);
    panel(0., 50., spine * 1.3, 19., 0.5, structure);
    for x in [-spine * 0.55, spine * 0.55] {
        line((x, 37.), (x, 25.), 0.8, equipment);
    }
    // Optical assembly on a mast, independent of the pressure vessel.
    line((0., -110.), (0., -119.), 0.8, ink);
    panel(0., -119., 17., 5., 1.3, equipment);
    p.circle_stroke(at(0., -119.), 2.0 * scale, Stroke::new(0.6_f32, ink));
    let bays: &[(f32, f32)] = match ship {
        ShipClass::Needle => &[(0., -64.)],
        ShipClass::Kestrel => &[(0., -53.)],
        ShipClass::Bastion => &[(0., -90.), (-54., -40.), (54., -40.)],
    };
    for (i, &(x, y)) in bays.iter().enumerate() {
        panel(x, y, 13., 15., 1.4, equipment);
        p.circle_stroke(at(x, y), 5.0 * scale, Stroke::new(0.65_f32, equipment));
        for dx in [-2., 2.] { line((x + dx, y - 3.), (x + dx, y - 14.), 1.2, equipment); }
        p.text(at(x + 10., y + 5.), Align2::LEFT_CENTER, format!("0{}", i + 1), FontId::monospace(8.), equipment);
    }
    let engines: &[f32] = match ship {
        ShipClass::Needle => &[0.], ShipClass::Kestrel => &[-20., 20.], ShipClass::Bastion => &[-36., 0., 36.],
    };
    for &x in engines {
        panel(x, 92., 12., 10., 0.9, ink);
        outline(&[(x - 5., 97.), (x + 5., 97.), (x + 10., 110.), (x - 10., 110.)]);
        line((x - 8., 106.), (x + 8., 106.), 0.5, structure);
        line((x - 2., 98.), (x - 5., 108.), 0.4, structure);
        line((x + 2., 98.), (x + 5., 108.), 0.4, structure);
    }
    p.line_segment(
        [at(-104., -115.), at(-104., 106.)],
        Stroke::new(0.45_f32, structure),
    );
    for y in [-115., 106.] {
        p.line_segment([at(-109., y), at(-99., y)], Stroke::new(0.45_f32, structure));
    }
    p.text(
        at(-108., 0.),
        Align2::RIGHT_CENTER,
        format!("{} m", ship.spec().length),
        FontId::monospace(9.),
        ink,
    );
    p.text(
        rect.left_top() + egui::vec2(5., 5.),
        Align2::LEFT_TOP,
        "DORSAL / SYSTEMS PLAN",
        FontId::monospace(9.),
        MUTED,
    );
    p.text(
        rect.right_bottom() - egui::vec2(5., 5.),
        Align2::RIGHT_BOTTOM,
        "OPTICS ◯   REACTOR ▣   BAYS ⊕",
        FontId::monospace(9.),
        MUTED,
    );
}
