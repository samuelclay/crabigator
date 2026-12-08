//! What every scene is driven by, whatever it draws (flow's `Scene`
//! interface in `hooks/styles.ts`), and the list of scenes.

use super::agents::AgentDial;
use super::cells::Cells;
use super::palette::SceneHue;

/// What shows over a scene: smoke after a failure or a compaction, blue
/// when the context is nearly full.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tint {
    #[default]
    Normal,
    Smoke,
    Blue,
}

/// The dials a scene reads each frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Dials {
    /// 0 draws nothing; 1 is calm idle; 10 is the busiest.
    pub strength: f64,
    pub waiting: bool,
    pub agents: Vec<AgentDial>,
    /// Above 0 while subagents run: more company in the scene.
    pub coverage_boost: f64,
    pub tint: Tint,
    /// Night, for the scenes that have one.
    pub night: bool,
    /// The session's hue (OKLCH degrees) for a scene's figure to wear (its
    /// balloon, skier, surfer, rocket): crabigator's, not flow's. `None`: the
    /// figure's own colours, as flow draws them.
    pub accent: Option<f64>,
    /// Suppress idle/waiting travel or motion that reads like active work
    /// (crabigator's rule, not flow's). `false` matches upstream flow's frames.
    pub still_at_rest: bool,
}

impl Dials {
    /// Whether crabigator's rest stillness applies: at the idle floor
    /// (`strength <= 1`) or waiting on user input.
    pub fn at_rest(&self) -> bool {
        self.still_at_rest && (self.strength <= 1.0 || self.waiting)
    }
}

impl Default for Dials {
    fn default() -> Self {
        Self {
            strength: 8.0,
            waiting: false,
            agents: Vec::new(),
            coverage_boost: 0.0,
            tint: Tint::Normal,
            night: false,
            accent: None,
            still_at_rest: true,
        }
    }
}

/// A scene: stepped a frame at a time, drawn into its own cell grid.
pub trait Scene {
    fn dials(&mut self) -> &mut Dials;
    fn ensure(&mut self, columns: usize, rows: usize);
    fn step(&mut self);
    /// The current frame's cells.
    fn grid(&mut self) -> &Cells;
}

/// A scene's entry in the list: its name, its main hue (for palettes), and
/// how to build one from a seed. (Every scene is told whether it's night; the
/// ones without a night ignore it.)
pub struct SceneDef {
    pub name: &'static str,
    /// How the whole frame turns toward the session's hue (palettes).
    pub hue: SceneHue,
    /// The scene has a figure that wears the session's hue instead (`accent`):
    /// its frame keeps its own colours, a sky its blue.
    pub figure: bool,
    pub make: fn(f64) -> Box<dyn Scene>,
}

/// Every scene, in flow's `/flow next` order.
pub fn scenes() -> &'static [SceneDef] {
    &SCENES
}

static SCENES: [SceneDef; 45] = [
    super::scenes::fire::DEF,
    super::scenes::warp::DEF,
    super::scenes::avalon::DEF,
    super::scenes::balloon::DEF,
    super::scenes::engine::DEF,
    super::scenes::rocket::FALCON,
    super::scenes::rocket::STARSHIP,
    super::scenes::surf::DEF,
    super::scenes::ski::DEF,
    super::scenes::bubbles::DEF,
    super::scenes::train::DEF,
    super::scenes::earthrise::DEF,
    super::scenes::doom::DEF,
    super::scenes::doom::DOOM3D,
    super::scenes::roadster::DEF,
    // Original Crabigator scenes — Batch 1
    super::scenes::lighthouse::DEF,
    super::scenes::aurora::DEF,
    super::scenes::submarine::DEF,
    super::scenes::lab::DEF,
    super::scenes::tetris::DEF,
    super::scenes::rain::DEF,
    // Batch 2
    super::scenes::bonsai::DEF,
    super::scenes::storm::DEF,
    super::scenes::cablecar::DEF,
    super::scenes::orrery::DEF,
    super::scenes::pinball::DEF,
    super::scenes::koi::DEF,
    // Batch 3
    super::scenes::espresso::DEF,
    super::scenes::volcano::DEF,
    super::scenes::sailboat::DEF,
    super::scenes::tesla::DEF,
    super::scenes::breakout::DEF,
    super::scenes::vinyl::DEF,
    // Batch 4
    super::scenes::aquarium::DEF,
    super::scenes::waterfall::DEF,
    super::scenes::metro::DEF,
    super::scenes::clockwork::DEF,
    super::scenes::invaders::DEF,
    super::scenes::hourglass::DEF,
    // Batch 5
    super::scenes::hearth::DEF,
    super::scenes::tidepool::DEF,
    super::scenes::biplane::DEF,
    super::scenes::printing::DEF,
    super::scenes::dungeon::DEF,
    super::scenes::synth::DEF,
];

/// A scene by name.
pub fn scene_def(name: &str) -> Option<&'static SceneDef> {
    SCENES.iter().find(|def| def.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_does_not_advance_scenes_or_change_later_frames() {
        for def in scenes() {
            for (columns, rows) in [(24, 8), (120, 5), (22, 50)] {
                let mut viewed = (def.make)(7.0);
                let mut skipped = (def.make)(7.0);
                for scene in [&mut viewed, &mut skipped] {
                    scene.ensure(columns, rows);
                    scene.dials().strength = 10.0;
                }
                for frame in 0..80 {
                    viewed.step();
                    skipped.step();
                    let first = viewed.grid().words.clone();
                    assert_eq!(
                        viewed.grid().words,
                        first,
                        "{} {columns}x{rows}, frame {frame}: repeated draw",
                        def.name
                    );
                    if frame % 3 != 0 {
                        assert_eq!(
                            skipped.grid().words,
                            first,
                            "{} {columns}x{rows}, frame {frame}: skipped draw",
                            def.name
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn custom_scenes_honor_accents_night_tints_idle_and_sizes() {
        use super::super::agents::{AgentDial, AgentState};
        use super::super::cells::DEFAULT_COLOR;

        let names = [
            // Batch 1
            "lighthouse",
            "aurora",
            "submarine",
            "lab",
            "tetris",
            "rain",
            // Batch 2
            "bonsai",
            "storm",
            "cablecar",
            "orrery",
            "pinball",
            "koi",
            // Batch 3
            "espresso",
            "volcano",
            "sailboat",
            "tesla",
            "breakout",
            "vinyl",
            // Batch 4
            "aquarium",
            "waterfall",
            "metro",
            "clockwork",
            "invaders",
            "hourglass",
            // Batch 5
            "hearth",
            "tidepool",
            "biplane",
            "printing",
            "dungeon",
            "synth",
        ];
        for name in names {
            let def = scene_def(name).expect(name);
            assert!(
                def.figure,
                "{name} should use curated per-scene accent washes"
            );

            // Strength 0 blanks cleanly.
            let mut blank = (def.make)(7.0);
            blank.ensure(15, 4);
            blank.dials().strength = 0.0;
            blank.step();
            assert!(
                blank
                    .grid()
                    .words
                    .chunks_exact(3)
                    .all(|c| c[0] == 0x20 && c[1] == DEFAULT_COLOR && c[2] == DEFAULT_COLOR),
                "{name} should blank at strength 0"
            );

            // Visible curated accent wash across sidebar sizes; Blue tint bypasses accent hue.
            for (cols, rows) in [(15, 4), (24, 8), (40, 12)] {
                let run = |accent: Option<f64>, night: bool, tint: Tint, strength: f64| {
                    let mut s = (def.make)(13.0);
                    s.ensure(cols, rows);
                    *s.dials() = Dials {
                        strength,
                        night,
                        tint,
                        accent,
                        ..Dials::default()
                    };
                    for _ in 0..90 {
                        s.step();
                    }
                    s.grid().words.clone()
                };
                let natural = run(None, false, Tint::Normal, 6.0);
                let violet = run(Some(305.0), false, Tint::Normal, 6.0);
                let gold = run(Some(85.0), false, Tint::Normal, 6.0);
                assert_ne!(
                    natural, violet,
                    "{name} {cols}x{rows}: accent should recolor"
                );
                assert_ne!(
                    violet, gold,
                    "{name} {cols}x{rows}: distinct hues should differ"
                );

                let blue_nat = run(None, false, Tint::Blue, 6.0);
                let blue_violet = run(Some(305.0), false, Tint::Blue, 6.0);
                assert_eq!(
                    blue_nat, blue_violet,
                    "{name} {cols}x{rows}: Blue tint suppresses accent"
                );

                let night = run(None, true, Tint::Normal, 6.0);
                assert_ne!(
                    natural, night,
                    "{name} {cols}x{rows}: night should transform frame"
                );

                let idle = run(None, false, Tint::Normal, 1.0);
                let peak = run(None, false, Tint::Normal, 10.0);
                assert_ne!(
                    idle, peak,
                    "{name} {cols}x{rows}: peak should differ from idle"
                );
            }

            // Tiny dashboard size, wide band, tall spine + companion lifecycle + Smoke + waiting.
            for (cols, rows) in [(6, 3), (15, 4), (120, 5), (22, 50)] {
                let mut s = (def.make)(42.0);
                s.ensure(cols, rows);
                s.dials().strength = 8.0;
                s.dials().accent = Some(195.0);
                s.dials().agents = (0..4)
                    .map(|i| AgentDial {
                        id: format!("a-{i}"),
                        state: match i {
                            1 => AgentState::Idle,
                            2 => AgentState::Waiting,
                            _ => AgentState::Working,
                        },
                        ok: i != 3,
                        task: String::new(),
                        kind: "worker".into(),
                        ms: 1000.0,
                    })
                    .collect();
                for _ in 0..45 {
                    s.step();
                }
                s.dials().tint = Tint::Smoke;
                s.dials().agents[3].state = AgentState::Done;
                for _ in 0..20 {
                    s.step();
                }
                let _ = s.grid();
                s.dials().tint = Tint::Normal;
                s.dials().waiting = true;
                s.dials().strength = 2.0;
                for _ in 0..20 {
                    s.step();
                }
                assert_eq!(s.grid().words.len(), cols * rows * 3);
            }
        }
    }
}
