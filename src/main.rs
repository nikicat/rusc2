use rust_sc2::prelude::*;

#[bot]
#[derive(Default)]
struct Rusc2Bot;

impl Player for Rusc2Bot {
    fn get_player_settings(&self) -> PlayerSettings<'_> {
        PlayerSettings::new(Race::Zerg).with_name("Rusc2")
    }

    fn on_start(&mut self) -> SC2Result<()> {
        Ok(())
    }

    fn on_step(&mut self, _iteration: usize) -> SC2Result<()> {
        Ok(())
    }
}

fn main() -> SC2Result<()> {
    run_vs_computer(
        &mut Rusc2Bot::default(),
        Computer::new(Race::Random, Difficulty::VeryEasy, None),
        "AcropolisLE",
        LaunchOptions::default(),
    )
}
