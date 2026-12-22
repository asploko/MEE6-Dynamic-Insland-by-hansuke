//! Física de mola (damped harmonic oscillator) com sub-stepping fixo de 0.5ms,
//! portada do Dynamic Island for Windows para animações fluidas em 60Hz–360Hz+.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimStyle {
    Default,
    Smooth,
    Bouncy,
    Snappy,
}

impl AnimStyle {
    pub const ALL: [AnimStyle; 4] = [
        AnimStyle::Default,
        AnimStyle::Smooth,
        AnimStyle::Bouncy,
        AnimStyle::Snappy,
    ];

    pub fn id(self) -> &'static str {
        match self {
            AnimStyle::Default => "default",
            AnimStyle::Smooth => "smooth",
            AnimStyle::Bouncy => "bouncy",
            AnimStyle::Snappy => "snappy",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "default" => Some(AnimStyle::Default),
            "smooth" => Some(AnimStyle::Smooth),
            "bouncy" => Some(AnimStyle::Bouncy),
            "snappy" => Some(AnimStyle::Snappy),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AnimStyle::Default => "Default",
            AnimStyle::Smooth => "Smooth",
            AnimStyle::Bouncy => "Bouncy",
            AnimStyle::Snappy => "Snappy",
        }
    }

    pub fn multipliers(self) -> (f32, f32) {
        match self {
            AnimStyle::Default => (1.0, 1.0),
            AnimStyle::Smooth => (1.0, 1.35), // Critically damped, zero bounce
            AnimStyle::Bouncy => (1.1, 0.70), // Underdamped, elastic Apple bounce
            AnimStyle::Snappy => (1.5, 1.25), // High stiffness, quick settle
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl Spring {
    pub fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    pub fn reset(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    /// Sub-stepping fixo de 0.0005s (idêntico ao Dynamic-Island-for-Windows)
    /// para estabilidade numérica perfeita em qualquer taxa de atualização.
    pub fn step(&mut self, mut total_dt: f32, stiffness: f32, damping: f32) {
        const FIXED_DT: f32 = 0.0005;
        if self.value == self.target && self.velocity == 0.0 {
            return;
        }
        total_dt = total_dt.clamp(0.0, 0.06);
        while total_dt > 0.0 {
            let dt = total_dt.min(FIXED_DT);
            let displacement = self.value - self.target;
            let acceleration = -stiffness * displacement - damping * self.velocity;
            self.velocity += acceleration * dt;
            self.value += self.velocity * dt;
            total_dt -= dt;
        }

        if self.is_settled() {
            self.reset(self.target);
        }
    }

    pub fn is_settled(&self) -> bool {
        // A 284 px, um passo de 0,5 ms a 0,022 px/s já arredonda para zero em f32.
        // Encerre esse resíduo sem interromper a passagem rápida pelo alvo.
        (self.value - self.target).abs() < 0.01 && self.velocity.abs() < 0.05
    }
}

#[derive(Debug, Clone)]
pub struct IslandPhysics {
    pub width: Spring,
    pub height: Spring,
    pub nudge: Spring,
    pub tab_pos: Spring,
    pub expand_t: Spring,
}

impl IslandPhysics {
    pub fn new(collapsed_w: f32, collapsed_h: f32) -> Self {
        Self {
            width: Spring::new(collapsed_w),
            height: Spring::new(collapsed_h),
            nudge: Spring::new(0.0),
            tab_pos: Spring::new(0.0),
            expand_t: Spring::new(0.0),
        }
    }

    /// Aplica um impulso elástico suave na Ilha (ao apertar +1 msg, OCR ou alerta).
    pub fn trigger_nudge(&mut self, impulse: f32) {
        self.nudge.velocity += impulse;
    }

    pub fn step(
        &mut self,
        dt: f32,
        target_w: f32,
        target_h: f32,
        target_tab: f32,
        target_expanded: bool,
        style: AnimStyle,
        speed: f32,
    ) -> bool {
        let dt = dt.clamp(0.001, 0.050) * speed.clamp(0.4, 2.5);
        let (stiff_mult, damp_mult) = style.multipliers();

        self.width.target = target_w;
        self.height.target = target_h;
        self.nudge.target = 0.0;
        self.tab_pos.target = target_tab;
        self.expand_t.target = if target_expanded { 1.0 } else { 0.0 };

        // Mola assimétrica: expansão elástica rápida, recolhimento calmo
        let (w_stiff, w_damp) = if target_w > self.width.value {
            (380.0 * stiff_mult, 26.0 * damp_mult)
        } else if target_w < self.width.value {
            (200.0 * stiff_mult, 28.0 * damp_mult)
        } else {
            (280.0 * stiff_mult, 24.0 * damp_mult)
        };

        let (h_stiff, h_damp) = if target_h > self.height.value {
            (380.0 * stiff_mult, 26.0 * damp_mult)
        } else if target_h < self.height.value {
            (200.0 * stiff_mult, 28.0 * damp_mult)
        } else {
            (280.0 * stiff_mult, 24.0 * damp_mult)
        };

        self.width.step(dt, w_stiff, w_damp);
        self.height.step(dt, h_stiff, h_damp);
        self.nudge.step(dt, 420.0 * stiff_mult, 22.0 * damp_mult);
        self.tab_pos.step(dt, 250.0, 31.0);
        self.expand_t.step(dt, 320.0 * stiff_mult, 28.0 * damp_mult);

        self.width.value = self.width.value.max(80.0);
        self.height.value = self.height.value.max(24.0);

        !(self.width.is_settled()
            && self.height.is_settled()
            && self.nudge.is_settled()
            && self.tab_pos.is_settled()
            && self.expand_t.is_settled())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_stops_requesting_frames_after_each_transition() {
        for style in AnimStyle::ALL {
            for fps in [30, 60, 120, 240, 1000] {
                let mut island = IslandPhysics::new(274.0, 38.0);
                for (w, h, tab, expanded) in [
                    (504.0, 338.0, 2.0, true),
                    (324.0, 40.0, 2.0, false),
                    (284.0, 38.0, 2.0, false),
                    (510.0, 368.0, 1.0, true),
                    (504.0, 394.0, 3.0, true),
                ] {
                    let mut step =
                        || island.step(1.0 / fps as f32, w, h, tab, expanded, style, 1.0);
                    assert!(step());
                    assert!(
                        (0..3 * fps).any(|_| !step()),
                        "{style:?} at {fps} FPS, {w}x{h}"
                    );
                    assert!(!step());
                    assert_eq!((island.width.value, island.height.value), (w, h));
                }
            }
        }
    }

    #[test]
    fn test_spring_converges_and_bouncy_overshoots() {
        let mut bouncy = IslandPhysics::new(240.0, 38.0);
        let mut max_w = 0.0f32;
        for _ in 0..120 {
            bouncy.step(1.0 / 60.0, 440.0, 230.0, 0.0, true, AnimStyle::Bouncy, 1.0);
            max_w = max_w.max(bouncy.width.value);
        }
        assert!(
            max_w > 440.5,
            "Bouncy deve ter overshoot elástico, got {max_w}"
        );
        assert!((bouncy.width.value - 440.0).abs() < 0.5);
        assert!((bouncy.height.value - 230.0).abs() < 0.5);

        let mut smooth = IslandPhysics::new(240.0, 38.0);
        let mut max_smooth = 0.0f32;
        for _ in 0..120 {
            smooth.step(1.0 / 60.0, 440.0, 230.0, 0.0, true, AnimStyle::Smooth, 1.0);
            max_smooth = max_smooth.max(smooth.width.value);
        }
        assert!(
            max_smooth <= 441.5,
            "Smooth deve ser quase criticamente amortecido, got {max_smooth}"
        );
        assert!((smooth.width.value - 440.0).abs() < 0.5);
    }
}
