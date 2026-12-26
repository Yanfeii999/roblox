use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use rand::Rng;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BgEffect {
    None,
    Sakura,
    Rain,
    Tsunami,
    Snow,
    Autumn,
}

impl BgEffect {
    pub fn label_lang(&self, vi: bool) -> &'static str {
        if vi {
            self.label()
        } else {
            match self {
                BgEffect::None => "None (Default)",
                BgEffect::Sakura => "Spring — Cherry Blossom",
                BgEffect::Rain => "Rain — Raindrops & Ripples",
                BgEffect::Tsunami => "Tsunami — Ocean Waves",
                BgEffect::Snow => "Winter — Snowfall",
                BgEffect::Autumn => "Autumn — Falling Maple Leaves",
            }
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            BgEffect::None => "Không (Mặc định)",
            BgEffect::Sakura => "Mùa Xuân — Hoa Anh Đào",
            BgEffect::Rain => "Mùa Hạ — Nắng Vàng & Hoa Hướng Dương",
            BgEffect::Tsunami => "Nguyên tố Sóng Thần — Sóng Cuộn Bọt Trắng",
            BgEffect::Snow => "Mùa Đông — Người Tuyết & Bông Tuyết",
            BgEffect::Autumn => "Mùa Thu — Lá Phong Vàng Rơi",
        }
    }

}

struct Particle {
    x: f32,
    y: f32,
    speed_y: f32,
    sway_phase: f32,
    size: f32,
}

pub struct EffectState {
    particles: Vec<Particle>,
    time: f32,
}

impl Default for EffectState {
    fn default() -> Self {
        let mut rng = rand::thread_rng();
        let particles = (0..72)
            .map(|_| Particle {
                x: rng.gen_range(0.0..1920.0),
                y: rng.gen_range(0.0..1080.0),
                speed_y: rng.gen_range(30.0..85.0),
                sway_phase: rng.gen_range(0.0..std::f32::consts::TAU),
                size: rng.gen_range(2.5..5.5),
            })
            .collect();
        Self {
            particles,
            time: 0.0,
        }
    }
}

impl EffectState {
    pub fn update_and_draw(
        &mut self,
        ctx: &egui::Context,
        effect: BgEffect,
        animate: bool,
        draw_border_decor: bool,
        rgb_border: bool,
        custom_border: Color32,
    ) {
        let dt = if animate {
            ctx.input(|i| i.stable_dt).min(0.1)
        } else {
            0.0
        };
        self.time += dt;

        let screen_rect = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("bg_effects_layer"),
        ));
        for particle in &mut self.particles {
            particle.x = particle.x.rem_euclid(screen_rect.width().max(1.0));
        }

        if animate && effect != BgEffect::None {
            ctx.request_repaint();
        }

        match effect {
            BgEffect::None => {}
            BgEffect::Sakura | BgEffect::Autumn => {
                let (c1, c2) = match effect {
                    BgEffect::Sakura => (
                        Color32::from_rgba_unmultiplied(255, 182, 193, 190),
                        Color32::from_rgba_unmultiplied(255, 105, 180, 150),
                    ),
                    _ => (
                        Color32::from_rgba_unmultiplied(245, 158, 11, 190),
                        Color32::from_rgba_unmultiplied(234, 88, 12, 150),
                    ),
                };
                for p in &mut self.particles {
                    p.y += p.speed_y * dt;
                    p.x += (self.time * 1.5 + p.sway_phase).sin() * 22.0 * dt;
                    if p.y > screen_rect.bottom() + 10.0 {
                        p.y = -10.0;
                        p.x = (p.x + 137.0) % screen_rect.width().max(100.0);
                    }
                    let center = Pos2::new(p.x, p.y);
                    let ornament_scale = if effect == BgEffect::Autumn { p.size * 2.5 } else { p.size * 1.5 };
                    draw_ornament(&painter, effect, center, ornament_scale, c1, c2);
                }
            }
            BgEffect::Snow => {
                for p in &mut self.particles {
                    p.y += p.speed_y * 0.55 * dt;
                    p.x += (self.time * 1.2 + p.sway_phase).sin() * 12.0 * dt;
                    if p.y > screen_rect.bottom() + 10.0 {
                        p.y = -10.0;
                        p.x = (p.x + 137.0) % screen_rect.width().max(100.0);
                    }
                    draw_ornament(
                        &painter,
                        BgEffect::Snow,
                        Pos2::new(p.x, p.y),
                        5.0 + p.size,
                        Color32::from_rgba_unmultiplied(225, 245, 255, 170),
                        Color32::from_rgba_unmultiplied(255, 255, 255, 220),
                    );
                }
            }
            BgEffect::Rain => {
                for p in &mut self.particles {
                    p.y += p.speed_y * 3.5 * dt;
                    p.x -= p.speed_y * 0.4 * dt;
                    if p.y > screen_rect.bottom() + 15.0 {
                        p.y = -15.0;
                        p.x = (p.x + 173.0) % screen_rect.width().max(100.0);
                    }
                    let start = Pos2::new(p.x, p.y);
                    let end = Pos2::new(p.x - 3.0, p.y + 14.0);
                    painter.line_segment(
                        [start, end],
                        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 160)),
                    );
                }
            }
            BgEffect::Tsunami => {
                let w = screen_rect.width();
                let bottom = screen_rect.bottom();
                let layers = [
                    (40.0, 1.8, 0.012, Color32::from_rgba_unmultiplied(0, 90, 160, 85)),
                    (28.0, 2.5, 0.018, Color32::from_rgba_unmultiplied(0, 140, 215, 105)),
                    (16.0, 3.3, 0.025, Color32::from_rgba_unmultiplied(120, 210, 255, 130)),
                ];
                for (base_h, speed, freq, color) in layers {
                    let mut points = Vec::with_capacity(64);
                    let steps = 60;
                    for i in 0..=steps {
                        let x = (i as f32 / steps as f32) * w;
                        let wave = (x * freq + self.time * speed).sin() * 9.0
                            + (x * freq * 2.1 - self.time * speed * 1.3).cos() * 4.5;
                        points.push(Pos2::new(x, bottom - base_h + wave));
                    }
                    painter.add(egui::Shape::line(
                        points.clone(),
                        Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(240, 250, 255, 170)),
                    ));
                    points.push(Pos2::new(w, bottom));
                    points.push(Pos2::new(0.0, bottom));
                    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
                }
            }
        }

        if draw_border_decor {
            let stroke_color = if rgb_border {
                ctx.request_repaint();
                let r = ((self.time * 2.0).sin() * 127.0 + 128.0) as u8;
                let g = ((self.time * 2.0 + 2.09).sin() * 127.0 + 128.0) as u8;
                let b = ((self.time * 2.0 + 4.18).sin() * 127.0 + 128.0) as u8;
                Color32::from_rgb(r, g, b)
            } else {
                custom_border
            };

            painter.rect_stroke(
                Rect::from_min_max(screen_rect.min + Vec2::splat(1.0), screen_rect.max - Vec2::splat(1.0)),
                6.0,
                Stroke::new(2.0_f32, stroke_color),
            );
            if effect != BgEffect::None {
                let ornament = custom_border;
                let count = 14;
                for i in 0..count {
                    let x = screen_rect.left() + 24.0 + i as f32 * (screen_rect.width() - 48.0) / (count - 1) as f32;
                    draw_ornament(&painter, effect, Pos2::new(x, screen_rect.top() + 12.0), 7.0, ornament, ornament);
                    draw_ornament(&painter, effect, Pos2::new(x, screen_rect.bottom() - 12.0), 7.0, ornament, ornament);
                }
            }
        }
    }
}

fn draw_ornament(painter: &egui::Painter, effect: BgEffect, center: Pos2, size: f32, color: Color32, center_color: Color32) {
    match effect {
        BgEffect::None => {}
        BgEffect::Snow => {
            for axis in 0..3 {
                let angle = axis as f32 * std::f32::consts::PI / 3.0;
                let direction = Vec2::new(angle.cos(), angle.sin());
                for sign in [-1.0, 1.0] {
                    let end = center + direction * size * sign;
                    painter.line_segment([center - direction * size * sign, end], Stroke::new(1.2_f32, color));
                    let branch_base = end - direction * (size * 0.28 * sign);
                    for branch_sign in [-1.0, 1.0] {
                        let branch_angle = angle + branch_sign * 0.8;
                        let branch = Vec2::new(branch_angle.cos(), branch_angle.sin()) * size * 0.32 * sign;
                        painter.line_segment([branch_base, branch_base + branch], Stroke::new(1.0_f32, color));
                    }
                }
            }
            painter.circle_filled(center, (size * 0.18).max(1.0), center_color);
        }
        BgEffect::Sakura => {
            for petal in 0..5 {
                let angle = petal as f32 * std::f32::consts::TAU / 5.0;
                let offset = Vec2::new(angle.cos(), angle.sin()) * size * 0.48;
                painter.circle_filled(center + offset, size * 0.34, color);
            }
            painter.circle_filled(center, size * 0.22, center_color);
        }
        BgEffect::Autumn => {
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                "🍁",
                egui::FontId::proportional(size * 2.0),
                color,
            );
        }
        BgEffect::Rain => {
            painter.line_segment([center + Vec2::new(-size * 0.4, -size), center + Vec2::new(size * 0.2, size)], Stroke::new(1.5_f32, color));
            painter.line_segment([center + Vec2::new(size * 0.35, -size * 0.65), center + Vec2::new(size * 0.85, size * 0.55)], Stroke::new(1.0_f32, center_color));
        }
        BgEffect::Tsunami => {
            for layer in 0..3 {
                let y = (layer as f32 - 1.0) * size * 0.38;
                let points = (0..=12).map(|i| {
                    let x = (i as f32 / 12.0 - 0.5) * size * 2.0;
                    center + Vec2::new(x, y + (x / size.max(1.0) * 2.4).sin() * size * 0.16)
                }).collect();
                painter.add(egui::Shape::line(points, Stroke::new(1.1_f32, if layer == 1 { center_color } else { color })));
            }
        }
    }
}
