use rust_sc2::prelude::*;
use std::cmp::Ordering;

use crate::config::StrategyConfig;
use crate::metrics::{Metrics, SNAPSHOT_INTERVAL_LOOPS, Snapshot};
use crate::sidecar::Sidecar;

#[bot]
#[derive(Default)]
pub struct Rusc2Bot {
    last_loop_distributed: u32,
    pub metrics: Metrics,
    pub config: StrategyConfig,
    /// Forfeit the game after this many game-loops; 0 disables.
    max_game_loops: u32,
    surrendered: bool,

    // Per-game context (set by batch runner before run_vs_computer).
    opponent_race: Race,
    map_name: String,
    difficulty: String,
    replay_path: String,
    git_sha: String,
    game_index: u32,
    started_ts: u64,
    actual_enemy_race: Option<Race>,
}

impl Rusc2Bot {
    pub fn set_config(&mut self, config: StrategyConfig) {
        self.config = config;
    }

    pub fn set_max_game_loops(&mut self, loops: u32) {
        self.max_game_loops = loops;
    }

    pub fn set_context(
        &mut self,
        opponent_race: Race,
        map_name: String,
        difficulty: String,
        replay_path: String,
        git_sha: String,
        game_index: u32,
        started_ts: u64,
    ) {
        self.opponent_race = opponent_race;
        self.map_name = map_name;
        self.difficulty = difficulty;
        self.replay_path = replay_path;
        self.git_sha = git_sha;
        self.game_index = game_index;
        self.started_ts = started_ts;
    }
}

impl Player for Rusc2Bot {
    fn get_player_settings(&self) -> PlayerSettings<'_> {
        PlayerSettings::new(Race::Zerg).with_name("Rusc2")
    }

    fn on_start(&mut self) -> SC2Result<()> {
        if let Some(townhall) = self.units.my.townhalls.first() {
            townhall.command(AbilityId::RallyWorkers, Target::Pos(self.start_center), false);
        }
        for u in &self.units.my.workers {
            if let Some(mineral) = self.units.mineral_fields.closest(u) {
                u.gather(mineral.tag(), false);
            }
        }
        if let Some(larva) = self.units.my.larvas.first() {
            larva.train(UnitTypeId::Drone, false);
        }
        self.subtract_resources(UnitTypeId::Drone, true);
        Ok(())
    }

    fn on_step(&mut self, _iteration: usize) -> SC2Result<()> {
        if self.max_game_loops > 0
            && !self.surrendered
            && self.state.observation.game_loop() > self.max_game_loops
        {
            eprintln!(
                "[rusc2] surrendering at game_loop={} (cap={})",
                self.state.observation.game_loop(),
                self.max_game_loops,
            );
            self.debug.end_game();
            self.surrendered = true;
            return Ok(());
        }
        self.distribute_workers();
        self.upgrades();
        self.build();
        self.order_units();
        self.execute_micro();
        self.record_metrics();
        Ok(())
    }

    fn on_event(&mut self, event: Event) -> SC2Result<()> {
        if let Event::RandomRaceDetected(race) = event {
            self.actual_enemy_race = Some(race);
        }
        Ok(())
    }

    fn on_end(&self, result: GameResult) -> SC2Result<()> {
        let result_str = match result {
            GameResult::Victory => "victory",
            GameResult::Defeat => "defeat",
            GameResult::Tie => "tie",
            GameResult::Undecided => "undecided",
        };
        let actual = self.actual_enemy_race.map(crate::cli::race_str);
        let sidecar = Sidecar {
            ts: self.started_ts,
            game_index: self.game_index,
            git_sha: &self.git_sha,
            strategy: &self.config.name,
            map: &self.map_name,
            difficulty: &self.difficulty,
            opponent_race: crate::cli::race_str(self.opponent_race),
            actual_enemy_race: actual,
            result: result_str,
            replay: &self.replay_path,
            metrics: &self.metrics,
        };
        let path = format!("{}.json", self.replay_path);
        if let Err(e) = sidecar.write(&path) {
            eprintln!("[rusc2] failed to write sidecar {path}: {e}");
        }
        Ok(())
    }
}

impl Rusc2Bot {
    const DISTRIBUTION_DELAY: u32 = 8;

    fn record_metrics(&mut self) {
        let loop_ = self.state.observation.game_loop();
        let supply_blocked = self.supply_left == 0 && self.supply_cap < 200;
        let larvas = self.units.my.larvas.len() as u64;

        // Snapshot any hatch state we care about up front so we can mutably
        // borrow self.metrics without conflicting with self.units.
        let hatch_state: Vec<(u64, bool)> = self
            .units
            .my
            .townhalls
            .iter()
            .ready()
            .map(|h| (h.tag(), h.has_buff(BuffId::QueenSpawnLarvaTimer)))
            .collect();

        let snapshot = if loop_ >= self.metrics.last_snapshot_loop + SNAPSHOT_INTERVAL_LOOPS {
            let workers = self.units.my.workers.len() as u32;
            let supply_used = self.supply_used as u32;
            let army_supply = supply_used.saturating_sub(workers);
            Some(Snapshot {
                loop_,
                minerals: self.minerals,
                vespene: self.vespene,
                supply_used,
                supply_cap: self.supply_cap as u32,
                workers,
                army_supply,
                larvas: self.units.my.larvas.len() as u32,
            })
        } else {
            None
        };

        let m = &mut self.metrics;
        m.total_loops = loop_;
        if supply_blocked {
            m.supply_block_loops += 1;
        }
        m.idle_larva_loop_sum += larvas;
        for (tag, has_buff) in hatch_state {
            let entry = m.inject_by_hatch.entry(tag).or_insert((0, 0, loop_));
            entry.0 += 1;
            if has_buff {
                entry.1 += 1;
            }
        }
        if let Some(snap) = snapshot {
            m.last_snapshot_loop = loop_;
            m.snapshots.push(snap);
        }
    }

    fn distribute_workers(&mut self) {
        if self.units.my.workers.is_empty() {
            return;
        }
        let mut idle_workers = self.units.my.workers.idle();
        let bases = self.units.my.townhalls.ready();

        let game_loop = self.state.observation.game_loop();
        let last_loop = &mut self.last_loop_distributed;
        if idle_workers.is_empty()
            && *last_loop + Self::DISTRIBUTION_DELAY + bases.len() as u32 > game_loop
        {
            return;
        }
        *last_loop = game_loop;

        let mineral_fields = &self.units.mineral_fields;
        if mineral_fields.is_empty() || bases.is_empty() {
            return;
        }

        let mut deficit_minings = Units::new();
        let mut deficit_geysers = Units::new();

        let mineral_tags = mineral_fields.iter().map(|m| m.tag()).collect::<Vec<u64>>();
        for base in &bases {
            match base.assigned_harvesters().cmp(&base.ideal_harvesters()) {
                Ordering::Less => (0..(base.ideal_harvesters().unwrap()
                    - base.assigned_harvesters().unwrap()))
                    .for_each(|_| {
                        deficit_minings.push(base.clone());
                    }),
                Ordering::Greater => {
                    let local_minerals = mineral_fields
                        .iter()
                        .closer(11.0, base)
                        .map(|m| m.tag())
                        .collect::<Vec<u64>>();

                    idle_workers.extend(
                        self.units
                            .my
                            .workers
                            .iter()
                            .filter(|u| {
                                u.target_tag().map_or(false, |target_tag| {
                                    local_minerals.contains(&target_tag)
                                        || (u.is_carrying_minerals() && target_tag == base.tag())
                                })
                            })
                            .take(
                                (base.assigned_harvesters().unwrap()
                                    - base.ideal_harvesters().unwrap())
                                    as usize,
                            )
                            .cloned(),
                    );
                }
                _ => {}
            }
        }

        let speed_upgrade = UpgradeId::Zerglingmovementspeed;
        let has_enough_gas = self.can_afford_upgrade(speed_upgrade)
            || self.has_upgrade(speed_upgrade)
            || self.is_ordered_upgrade(speed_upgrade);
        let target_gas_workers = Some(if has_enough_gas {
            self.config.economy.gas_workers_post_speed
        } else {
            self.config.economy.gas_workers_pre_speed
        });

        self.units.my.gas_buildings.iter().ready().for_each(|gas| {
            match gas.assigned_harvesters().cmp(&target_gas_workers) {
                Ordering::Less => {
                    idle_workers.extend(self.units.my.workers.filter(|u| {
                        u.target_tag()
                            .map_or(false, |target_tag| mineral_tags.contains(&target_tag))
                    }));
                    (0..(gas.ideal_harvesters().unwrap() - gas.assigned_harvesters().unwrap()))
                        .for_each(|_| {
                            deficit_geysers.push(gas.clone());
                        });
                }
                Ordering::Greater => {
                    idle_workers.extend(
                        self.units
                            .my
                            .workers
                            .iter()
                            .filter(|u| {
                                u.target_tag().map_or(false, |target_tag| {
                                    target_tag == gas.tag()
                                        || (u.is_carrying_vespene()
                                            && target_tag == bases.closest(gas).unwrap().tag())
                                })
                            })
                            .take(
                                (gas.assigned_harvesters().unwrap()
                                    - gas.ideal_harvesters().unwrap())
                                    as usize,
                            )
                            .cloned(),
                    );
                }
                _ => {}
            }
        });

        let minerals_near_base =
            if idle_workers.len() > deficit_minings.len() + deficit_geysers.len() {
                let minerals = mineral_fields
                    .filter(|m| bases.iter().any(|base| base.is_closer(11.0, *m)));
                if minerals.is_empty() { None } else { Some(minerals) }
            } else {
                None
            };

        for u in &idle_workers {
            if let Some(closest) = deficit_geysers.closest(u) {
                let tag = closest.tag();
                deficit_geysers.remove(tag);
                u.gather(tag, false);
            } else if let Some(closest) = deficit_minings.closest(u) {
                u.gather(
                    mineral_fields
                        .closer(11.0, closest)
                        .max(|m| m.mineral_contents().unwrap_or(0))
                        .unwrap()
                        .tag(),
                    false,
                );
                let tag = closest.tag();
                deficit_minings.remove(tag);
            } else if u.is_idle() {
                if let Some(mineral) = minerals_near_base.as_ref().and_then(|ms| ms.closest(u)) {
                    u.gather(mineral.tag(), false);
                }
            }
        }
    }

    fn order_units(&mut self) {
        if self.minerals < 50 {
            return;
        }

        let queen = UnitTypeId::Queen;
        if self.counter().all().count(queen) < self.units.my.townhalls.len()
            && self.can_afford(queen, true)
        {
            if let Some(townhall) = self.units.my.townhalls.first() {
                townhall.train(queen, false);
                self.subtract_resources(queen, true);
            }
        }

        if self.units.my.larvas.is_empty() {
            return;
        }

        let over = UnitTypeId::Overlord;
        if self.supply_left < self.config.supply.overlord_margin
            && self.supply_cap < 200
            && (self.counter().ordered().count(over) as u32)
                < self.config.supply.max_ordered_overlords
            && self.can_afford(over, false)
        {
            if let Some(larva) = self.units.my.larvas.pop() {
                larva.train(over, false);
                self.subtract_resources(over, false);
            }
        }

        let drone = UnitTypeId::Drone;
        let bases = self.counter().all().count(UnitTypeId::Hatchery) as u32;
        let worker_target = self
            .config
            .economy
            .worker_cap
            .min(bases * self.config.economy.workers_per_base);
        if self.supply_workers < worker_target && self.can_afford(drone, true) {
            if let Some(larva) = self.units.my.larvas.pop() {
                larva.train(drone, false);
                self.subtract_resources(drone, true);
            }
        }

        let zergling = UnitTypeId::Zergling;
        if self.can_afford(zergling, true) {
            if let Some(larva) = self.units.my.larvas.pop() {
                larva.train(zergling, false);
                self.subtract_resources(zergling, true);
            }
        }
    }

    fn get_builder(&self, pos: Point2, mineral_tags: &[u64]) -> Option<&Unit> {
        self.units
            .my
            .workers
            .iter()
            .filter(|u| {
                !(u.is_constructing()
                    || u.is_returning()
                    || u.is_carrying_resource()
                    || (u.is_gathering()
                        && u.target_tag().map_or(true, |tag| !mineral_tags.contains(&tag))))
            })
            .closest(pos)
    }

    fn build(&mut self) {
        if self.minerals < 75 {
            return;
        }

        let mineral_tags = self
            .units
            .mineral_fields
            .iter()
            .map(|u| u.tag())
            .collect::<Vec<u64>>();

        let pool = UnitTypeId::SpawningPool;
        if self.counter().all().count(pool) == 0 && self.can_afford(pool, false) {
            let place = self.start_location.towards(self.game_info.map_center, 6.0);
            if let Some(location) = self.find_placement(pool, place, Default::default()) {
                if let Some(builder) = self.get_builder(location, &mineral_tags) {
                    builder.build(pool, location, false);
                    self.subtract_resources(pool, false);
                }
            }
        }

        let extractor = UnitTypeId::Extractor;
        if self.counter().all().count(extractor) == 0 && self.can_afford(extractor, false) {
            let start = self.start_location;
            if let Some(geyser) = self.find_gas_placement(start) {
                if let Some(builder) = self.get_builder(geyser.position(), &mineral_tags) {
                    builder.build_gas(geyser.tag(), false);
                    self.subtract_resources(extractor, false);
                }
            }
        }

        let hatchery = UnitTypeId::Hatchery;
        if self.can_afford(hatchery, false) {
            if let Some(exp) = self.get_expansion() {
                if let Some(builder) = self.get_builder(exp.loc, &mineral_tags) {
                    builder.build(hatchery, exp.loc, false);
                    self.subtract_resources(hatchery, false);
                }
            }
        }
    }

    fn upgrades(&mut self) {
        let speed_upgrade = UpgradeId::Zerglingmovementspeed;
        if !(self.has_upgrade(speed_upgrade) || self.is_ordered_upgrade(speed_upgrade))
            && self.can_afford_upgrade(speed_upgrade)
        {
            if let Some(pool) = self
                .units
                .my
                .structures
                .iter()
                .find(|s| s.type_id() == UnitTypeId::SpawningPool)
            {
                pool.research(speed_upgrade, false);
                self.subtract_upgrade_cost(speed_upgrade);
            }
        }
    }

    fn execute_micro(&self) {
        let mut queens = self.units.my.units.filter(|u| {
            u.type_id() == UnitTypeId::Queen
                && !u.is_using(AbilityId::EffectInjectLarva)
                && u.has_ability(AbilityId::EffectInjectLarva)
        });
        if !queens.is_empty() {
            self.units
                .my
                .townhalls
                .iter()
                .filter(|h| {
                    !h.has_buff(BuffId::QueenSpawnLarvaTimer)
                        || h.buff_duration_remain().unwrap() * 20 > h.buff_duration_max().unwrap()
                })
                .for_each(|h| {
                    if let Some(queen) = queens.closest(h) {
                        queen.command(AbilityId::EffectInjectLarva, Target::Tag(h.tag()), false);
                        let tag = queen.tag();
                        queens.remove(tag);
                    }
                });
        }

        let zerglings = self.units.my.units.of_type(UnitTypeId::Zergling);
        if zerglings.is_empty() {
            return;
        }

        let speed_upgrade = UpgradeId::Zerglingmovementspeed;
        let speed_upgrade_is_almost_ready = self.has_upgrade(speed_upgrade)
            || self.upgrade_progress(speed_upgrade) >= self.config.army.attack_when_speed_progress;

        let defense_radius = self.config.army.defense_radius;
        let targets = if speed_upgrade_is_almost_ready {
            self.units.enemy.all.ground()
        } else {
            self.units.enemy.all.filter(|e| {
                !e.is_flying()
                    && self
                        .units
                        .my
                        .townhalls
                        .iter()
                        .any(|h| h.is_closer(defense_radius, *e))
            })
        };
        if !targets.is_empty() {
            for u in &zerglings {
                if let Some(target) = targets
                    .iter()
                    .in_range_of(u, 0.0)
                    .min_by_key(|t| t.hits())
                    .or_else(|| targets.closest(u))
                {
                    u.attack(Target::Pos(target.position()), false);
                }
            }
        } else {
            let target = if speed_upgrade_is_almost_ready {
                self.enemy_start
            } else {
                self.start_location.towards(self.start_center, -8.0)
            };
            for u in &zerglings {
                u.move_to(Target::Pos(target), false);
            }
        }
    }
}
