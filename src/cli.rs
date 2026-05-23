use rust_sc2::prelude::*;
use std::path::PathBuf;

pub struct Cli {
    pub games_per_cell: u32,
    pub races: Vec<Race>,
    pub maps: Vec<String>,
    pub difficulty: Difficulty,
    pub strategy: String,
    pub batch: Option<PathBuf>,
    pub realtime: bool,
}

impl Default for Cli {
    fn default() -> Self {
        Cli {
            games_per_cell: 1,
            races: vec![Race::Random],
            maps: vec!["AcropolisLE".to_string()],
            difficulty: Difficulty::Hard,
            strategy: "zerg_rush".into(),
            batch: None,
            realtime: false,
        }
    }
}

impl Cli {
    pub fn parse_from_env() -> Result<Self, String> {
        Self::parse(std::env::args().skip(1).collect())
    }

    pub fn parse(argv: Vec<String>) -> Result<Self, String> {
        let mut cli = Cli::default();
        let mut i = 0;
        while i < argv.len() {
            let arg = &argv[i];
            i += 1;
            let mut take_val = |flag: &str| -> Result<String, String> {
                if i >= argv.len() {
                    return Err(format!("flag {flag} needs a value"));
                }
                let v = argv[i].clone();
                i += 1;
                Ok(v)
            };
            match arg.as_str() {
                "--games-per-cell" | "-n" => {
                    cli.games_per_cell = take_val(arg)?
                        .parse()
                        .map_err(|e| format!("invalid --games-per-cell: {e}"))?;
                }
                "--races" => {
                    cli.races = take_val(arg)?
                        .split(',')
                        .map(parse_race)
                        .collect::<Result<_, _>>()?;
                }
                "--maps" => {
                    cli.maps = take_val(arg)?.split(',').map(String::from).collect();
                }
                "--difficulty" | "-d" => {
                    cli.difficulty = parse_difficulty(&take_val(arg)?)?;
                }
                "--strategy" | "-s" => {
                    cli.strategy = take_val(arg)?;
                }
                "--batch" | "-b" => {
                    cli.batch = Some(PathBuf::from(take_val(arg)?));
                }
                "--realtime" => {
                    cli.realtime = true;
                }
                "--help" | "-h" => {
                    eprintln!("{HELP}");
                    std::process::exit(0);
                }
                other => return Err(format!("unknown argument: {other}")),
            }
        }
        if cli.races.is_empty() {
            return Err("--races cannot be empty".into());
        }
        if cli.maps.is_empty() {
            return Err("--maps cannot be empty".into());
        }
        Ok(cli)
    }

    pub fn total_games(&self) -> u32 {
        self.games_per_cell * self.races.len() as u32 * self.maps.len() as u32
    }
}

const HELP: &str = "rusc2 — Zerg bot batch runner

Usage:
  rusc2 [--games-per-cell N] [--races zerg,terran,protoss,random]
        [--maps AcropolisLE,ThunderbirdLE] [--difficulty hard]
        [--strategy zerg_rush] [--realtime]
  rusc2 --batch configs/batches/baseline.toml

Defaults: --games-per-cell 1 --races random --maps AcropolisLE
          --difficulty hard --strategy zerg_rush

When --batch is given, ad-hoc race/map/difficulty/strategy flags are
ignored in favor of the batch file's [[run]] entries. --realtime still
applies if the batch file does not set realtime.
";

pub fn parse_race(s: &str) -> Result<Race, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "zerg" | "z" => Ok(Race::Zerg),
        "terran" | "t" => Ok(Race::Terran),
        "protoss" | "p" => Ok(Race::Protoss),
        "random" | "r" => Ok(Race::Random),
        other => Err(format!("unknown race: {other}")),
    }
}

pub fn parse_difficulty(s: &str) -> Result<Difficulty, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "veryeasy" | "very-easy" => Ok(Difficulty::VeryEasy),
        "easy" => Ok(Difficulty::Easy),
        "medium" => Ok(Difficulty::Medium),
        "mediumhard" | "medium-hard" => Ok(Difficulty::MediumHard),
        "hard" => Ok(Difficulty::Hard),
        "harder" => Ok(Difficulty::Harder),
        "veryhard" | "very-hard" => Ok(Difficulty::VeryHard),
        "cheatvision" => Ok(Difficulty::CheatVision),
        "cheatmoney" => Ok(Difficulty::CheatMoney),
        "cheatinsane" => Ok(Difficulty::CheatInsane),
        other => Err(format!("unknown difficulty: {other}")),
    }
}

pub fn race_str(r: Race) -> &'static str {
    match r {
        Race::Zerg => "zerg",
        Race::Terran => "terran",
        Race::Protoss => "protoss",
        Race::Random => "random",
    }
}

pub fn difficulty_str(d: Difficulty) -> &'static str {
    match d {
        Difficulty::VeryEasy => "veryeasy",
        Difficulty::Easy => "easy",
        Difficulty::Medium => "medium",
        Difficulty::MediumHard => "mediumhard",
        Difficulty::Hard => "hard",
        Difficulty::Harder => "harder",
        Difficulty::VeryHard => "veryhard",
        Difficulty::CheatVision => "cheatvision",
        Difficulty::CheatMoney => "cheatmoney",
        Difficulty::CheatInsane => "cheatinsane",
    }
}
