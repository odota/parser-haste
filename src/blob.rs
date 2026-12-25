use std::collections::{BTreeMap, HashSet};

use foldhash::fast::RandomState as FoldHasher;
use hashbrown::HashMap;
use indexmap::IndexMap;
use serde::Serialize;

type OrderedMap<K, V> = IndexMap<K, V, FoldHasher>;
use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::entry::Entry;

const TEAMFIGHT_COOLDOWN: i32 = 15;
const WK_HERO: &str = "npc_dota_hero_skeleton_king";
const WK_REINCARNATION_MODIFIER: &str = "modifier_skeleton_king_reincarnation";
const AEGIS_EXPIRY_SECONDS: i32 = 300;
const WK_REVIVE_MAX_SECONDS: i32 = 4;
const GOLD_REASON_DEATH: i32 = 1;
const GOLD_REASON_HERO_KILL: i32 = 12;
const SMOKE_MODIFIER: &str = "modifier_smoke_of_deceit";
const SMOKE_LINGER_SECONDS: i32 = 30;
const SMOKE_MAX_SECONDS: i32 = 35;

const DT_OFFSETS: [i32; 5] = [0, 1, -1, 2, -2];
const LOGGED_DEATH_OFFSETS: [i32; 3] = [1, 0, 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeathOutcome {
    Normal,
    Reincarnation,
    TeamfightHero,
}

#[derive(Debug, Serialize)]
pub struct ParsedData {
    pub version: i32,
    pub match_id: i64,
    pub teamfights: Vec<Teamfight>,
    pub pauses: Vec<Pause>,
    pub objectives: Vec<Entry>,
    pub chat: Vec<Entry>,
    pub radiant_gold_adv: Vec<i32>,
    pub radiant_xp_adv: Vec<i32>,
    pub cosmetics: OrderedMap<String, i32>,
    pub draft_timings: Vec<JsonValue>,
    pub players: Vec<PlayerData>,
}

#[derive(Debug, Serialize)]
pub struct Pause {
    pub time: i32,
    pub duration: i32,
}

#[derive(Debug, Serialize)]
pub struct Teamfight {
    pub start: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<i32>,
    pub last_death: i32,
    pub deaths: i32,
    pub players: Vec<TeamfightPlayer>,
}

#[derive(Debug, Default, Serialize)]
pub struct TeamfightPlayer {
    pub deaths_pos: OrderedMap<String, OrderedMap<String, i32>>,
    pub ability_uses: OrderedMap<String, i32>,
    pub ability_targets: OrderedMap<String, i32>,
    pub item_uses: OrderedMap<String, i32>,
    pub killed: OrderedMap<String, i32>,
    pub deaths: i32,
    pub buybacks: i32,
    pub damage: i32,
    pub healing: i32,
    pub gold_delta: i32,
    pub xp_delta: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xp_start: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xp_end: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct PlayerData {
    pub player_slot: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obs_placed: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sen_placed: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creeps_stacked: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camps_stacked: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rune_pickups: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firstblood_claimed: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teamfight_participation: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub towers_killed: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roshans_killed: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observers_placed: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stuns: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub performance_others: Option<OrderedMap<String, i32>>,
    pub max_hero_hit: Entry,
    pub times: Vec<i32>,
    pub gold_t: Vec<i32>,
    pub lh_t: Vec<i32>,
    pub dn_t: Vec<i32>,
    pub xp_t: Vec<i32>,
    pub networth_t: Vec<i32>,
    pub camps_stacked_t: Vec<i32>,
    pub tower_damage_t: Vec<i32>,
    pub hero_damage_t: Vec<i32>,
    pub hero_healing_t: Vec<i32>,
    pub obs_log: Vec<Entry>,
    pub sen_log: Vec<Entry>,
    pub obs_left_log: Vec<Entry>,
    pub sen_left_log: Vec<Entry>,
    pub purchase_log: Vec<JsonMap<String, JsonValue>>,
    pub kills_log: Vec<JsonMap<String, JsonValue>>,
    pub deaths_log: Vec<JsonMap<String, JsonValue>>,
    pub assists_log: Vec<JsonMap<String, JsonValue>>,
    pub buyback_log: Vec<Entry>,
    pub runes_log: Vec<JsonMap<String, JsonValue>>,
    pub connection_log: Vec<Entry>,
    pub lane_pos: OrderedMap<String, OrderedMap<String, i32>>,
    pub obs: OrderedMap<String, OrderedMap<String, i32>>,
    pub sen: OrderedMap<String, OrderedMap<String, i32>>,
    pub actions: OrderedMap<String, i32>,
    pub pings: OrderedMap<String, i32>,
    pub purchase: OrderedMap<String, i32>,
    pub gold_reasons: OrderedMap<String, i32>,
    pub xp_reasons: OrderedMap<String, i32>,
    pub killed: OrderedMap<String, i32>,
    pub item_uses: OrderedMap<String, i32>,
    pub ability_uses: OrderedMap<String, i32>,
    pub ability_targets: OrderedMap<String, OrderedMap<String, i32>>,
    pub damage_targets: OrderedMap<String, OrderedMap<String, i32>>,
    pub hero_hits: OrderedMap<String, i32>,
    pub damage: OrderedMap<String, i32>,
    pub damage_taken: OrderedMap<String, i32>,
    pub damage_inflictor: OrderedMap<String, i32>,
    pub runes: OrderedMap<String, i32>,
    pub killed_by: OrderedMap<String, i32>,
    pub kill_streaks: OrderedMap<String, i32>,
    pub multi_kills: OrderedMap<String, i32>,
    pub life_state: OrderedMap<String, i32>,
    pub healing: OrderedMap<String, i32>,
    pub damage_inflictor_received: OrderedMap<String, i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub randomed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repicked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pred_vict: Option<bool>,
    pub neutral_tokens_log: Vec<JsonMap<String, JsonValue>>,
    pub neutral_item_history: Vec<JsonMap<String, JsonValue>>,
}

impl Teamfight {
    fn new(start: i32, last_death: i32) -> Self {
        Self {
            start,
            end: None,
            last_death,
            deaths: 0,
            players: (0..10).map(|_| TeamfightPlayer::default()).collect(),
        }
    }
}

impl PlayerData {
    fn new() -> Self {
        Self {
            player_slot: 0,
            obs_placed: Some(0),
            sen_placed: Some(0),
            creeps_stacked: Some(0),
            camps_stacked: Some(0),
            rune_pickups: Some(0),
            firstblood_claimed: Some(0),
            teamfight_participation: Some(0.0),
            towers_killed: Some(0),
            roshans_killed: Some(0),
            observers_placed: Some(0),
            stuns: Some(0.0),
            performance_others: None,
            max_hero_hit: Entry::default(),
            times: Vec::with_capacity(64),
            gold_t: Vec::with_capacity(64),
            lh_t: Vec::with_capacity(64),
            dn_t: Vec::with_capacity(64),
            xp_t: Vec::with_capacity(64),
            networth_t: Vec::with_capacity(64),
            camps_stacked_t: Vec::with_capacity(64),
            tower_damage_t: Vec::with_capacity(64),
            hero_damage_t: Vec::with_capacity(64),
            hero_healing_t: Vec::with_capacity(64),
            obs_log: Vec::new(),
            sen_log: Vec::new(),
            obs_left_log: Vec::new(),
            sen_left_log: Vec::new(),
            purchase_log: Vec::with_capacity(32),
            kills_log: Vec::with_capacity(16),
            deaths_log: Vec::with_capacity(16),
            assists_log: Vec::with_capacity(16),
            buyback_log: Vec::new(),
            runes_log: Vec::new(),
            connection_log: Vec::new(),
            lane_pos: OrderedMap::default(),
            obs: OrderedMap::default(),
            sen: OrderedMap::default(),
            actions: OrderedMap::default(),
            pings: OrderedMap::default(),
            purchase: OrderedMap::default(),
            gold_reasons: OrderedMap::default(),
            xp_reasons: OrderedMap::default(),
            killed: OrderedMap::default(),
            item_uses: OrderedMap::default(),
            ability_uses: OrderedMap::default(),
            ability_targets: OrderedMap::default(),
            damage_targets: OrderedMap::default(),
            hero_hits: OrderedMap::default(),
            damage: OrderedMap::default(),
            damage_taken: OrderedMap::default(),
            damage_inflictor: OrderedMap::default(),
            runes: OrderedMap::default(),
            killed_by: OrderedMap::default(),
            kill_streaks: OrderedMap::default(),
            multi_kills: OrderedMap::default(),
            life_state: OrderedMap::default(),
            healing: OrderedMap::default(),
            damage_inflictor_received: OrderedMap::default(),
            randomed: Some(false),
            repicked: Some(false),
            pred_vict: Some(false),
            neutral_tokens_log: Vec::new(),
            neutral_item_history: Vec::new(),
        }
    }
}

impl ParsedData {
    fn new() -> Self {
        Self {
            version: 22,
            match_id: 0,
            teamfights: Vec::new(),
            pauses: Vec::new(),
            objectives: Vec::new(),
            chat: Vec::new(),
            radiant_gold_adv: Vec::with_capacity(64),
            radiant_xp_adv: Vec::with_capacity(64),
            cosmetics: OrderedMap::default(),
            draft_timings: Vec::new(),
            players: (0..10).map(|_| PlayerData::new()).collect(),
        }
    }
}

#[derive(Default)]
struct BlobMetadata {
    hero_to_slot: HashMap<String, i32>,
    slot_to_player_slot: HashMap<i32, i32>,
    hero_id_to_slot: HashMap<i32, i32>,
    ability_levels: HashMap<String, HashMap<String, i32>>,
}

struct AssistRecord {
    time: i32,
    slot: i32,
    key: String,
    ambiguous: bool,
}

struct CountedDeath {
    slot: i32,
    time: Option<i32>,
    victim: String,
    killer_slot: Option<i32>,
    listed: Vec<i32>,
    logged_idx: Option<usize>,
}

#[derive(Default)]
struct BlobBuilder {
    hero_healing_minute_by_slot: HashMap<i32, HashMap<i32, i32>>,
    hero_healing_cum_by_slot: HashMap<i32, i32>,
    aegis_pickups_by_slot: HashMap<i32, Vec<[i32; 2]>>,
    reincarnation_times_by_slot: HashMap<i32, Vec<i32>>,
    dead_windows_by_slot: HashMap<i32, Vec<[i32; 2]>>,
    buyback_times_by_slot: HashMap<i32, Vec<i32>>,
    death_gold_by_slot: HashMap<i32, HashMap<i32, i32>>,
    kill_gold_by_team: HashMap<bool, HashMap<i32, i32>>,
    kill_gold_taken_by: HashMap<String, (usize, usize)>, // key -> (player_slot_idx, deaths_log_idx)
    last_kill_gold_key: Option<String>,
    shared_gold_fed: bool,
    wk_slot: Option<i32>,
    smoke_windows_by_slot: HashMap<i32, Vec<[i32; 2]>>,
    assist_log: Vec<AssistRecord>,
    credited_killer: HashMap<usize, i32>,
}

pub fn create_parsed_data_blob(entries: &[Entry]) -> ParsedData {
    let mut meta = process_blob_metadata(entries);
    let mut pd = ParsedData::new();
    let mut b = BlobBuilder::default();

    b.precompute_all(entries, &meta, &mut pd);

    let mut teamfights: Vec<Teamfight> = Vec::with_capacity(16);
    let mut reincarnation_deaths: HashSet<usize> = HashSet::new();
    let mut curr_teamfight: Option<Teamfight> = None;

    for (idx, e) in entries.iter().enumerate() {
        let Some(kind) = e.r#type.as_deref() else {
            continue;
        };
        match kind {
            "DOTA_COMBATLOG_DAMAGE" => b.handle_damage(e, &mut pd, &meta),
            "DOTA_COMBATLOG_HEAL" => b.handle_heal(e, &mut pd, &meta),
            "DOTA_COMBATLOG_DEATH" => {
                match b.handle_death(idx, e, &mut pd, &meta) {
                    DeathOutcome::Reincarnation => {
                        reincarnation_deaths.insert(idx);
                    }
                    DeathOutcome::TeamfightHero => {
                        let tf = curr_teamfight.get_or_insert_with(|| {
                            Teamfight::new(e.time - TEAMFIGHT_COOLDOWN, e.time)
                        });
                        tf.last_death = e.time;
                        tf.deaths += 1;
                    }
                    DeathOutcome::Normal => {}
                }
            }
            "DOTA_COMBATLOG_ABILITY" => b.handle_ability(e, &mut pd, &meta),
            "DOTA_ABILITY_LEVEL" => b.handle_ability_level(e, &mut meta),
            "DOTA_COMBATLOG_ITEM" => b.handle_item_use(e, &mut pd, &meta),
            "DOTA_COMBATLOG_GOLD" => b.handle_gold(e, &mut pd, &meta),
            "DOTA_COMBATLOG_XP" => b.handle_xp(e, &mut pd, &meta),
            "DOTA_COMBATLOG_PURCHASE" => b.handle_purchase(e, &mut pd, &meta),
            "DOTA_COMBATLOG_BUYBACK" => b.handle_buyback(e, &mut pd, &meta),
            "DOTA_COMBATLOG_MULTIKILL" => b.handle_multikill(e, &mut pd, &meta),
            "DOTA_COMBATLOG_KILLSTREAK" => b.handle_killstreak(e, &mut pd, &meta),
            "pings" => {
                if let Some(p) = get_player_mut(&mut pd, e.slot) {
                    *p.pings.entry("0".into()).or_insert(0) += 1;
                }
            }
            "actions" => {
                if let Some(p) = get_player_mut(&mut pd, e.slot) {
                    let k = e.key.clone().unwrap_or_default();
                    *p.actions.entry(k).or_insert(0) += 1;
                }
            }
            "CHAT_MESSAGE_RUNE_PICKUP" => b.handle_rune_pickup(e, &mut pd),
            "CHAT_MESSAGE_RECONNECT" => b.handle_connection(e, &mut pd, &meta, "reconnect"),
            "CHAT_MESSAGE_DISCONNECT_WAIT_FOR_RECONNECT" => {
                b.handle_connection(e, &mut pd, &meta, "disconnect")
            }
            "CHAT_MESSAGE_FIRSTBLOOD" => b.handle_firstblood(e, &mut pd, &meta),
            "CHAT_MESSAGE_AEGIS"
            | "CHAT_MESSAGE_AEGIS_STOLEN"
            | "CHAT_MESSAGE_DENIED_AEGIS" => b.handle_aegis_event(e, &mut pd, &meta),
            "CHAT_MESSAGE_ROSHAN_KILL" => b.handle_roshan_kill(e, &mut pd),
            "CHAT_MESSAGE_MINIBOSS_KILL" => b.handle_miniboss_kill(e, &mut pd, &meta),
            "CHAT_MESSAGE_COURIER_LOST" => b.handle_courier_lost(e, &mut pd, &meta),
            "chat" | "chatwheel" => pd.chat.push(copy_for_expand(e, &meta)),
            "interval" => {
                b.handle_interval(e, &mut pd);
                if e.time >= 0 {
                    if let Some(tf) = curr_teamfight.as_mut() {
                        if e.time - tf.last_death >= TEAMFIGHT_COOLDOWN {
                            let mut finished = curr_teamfight.take().unwrap();
                            finished.end = Some(e.time);
                            if finished.deaths >= 3 {
                                teamfights.push(finished);
                            }
                        }
                    }
                }
            }
            "obs" => b.handle_ward_placed(e, &mut pd, &meta, true),
            "sen" => b.handle_ward_placed(e, &mut pd, &meta, false),
            "obs_left" => b.handle_ward_left(e, &mut pd, &meta, true),
            "sen_left" => b.handle_ward_left(e, &mut pd, &meta, false),
            "player_slot" => {
                if let (Some(k), Some(v)) = (e.key.as_deref(), e.value) {
                    if let Ok(idx_slot) = k.parse::<usize>() {
                        if idx_slot < pd.players.len() {
                            pd.players[idx_slot].player_slot = v;
                        }
                    }
                }
            }
            "cosmetics" => {
                if let Some(k) = e.key.as_deref() {
                    if let Ok(cm) = serde_json::from_str::<OrderedMap<String, i32>>(k) {
                        pd.cosmetics = cm;
                    }
                }
            }
            "neutral_token" => b.handle_neutral_token(e, &mut pd, &meta),
            "neutral_item_history" => b.handle_neutral_item_history(e, &mut pd, &meta),
            _ => {}
        }
    }

    for assist in &b.assist_log {
        if let Some(p) = get_player_mut(&mut pd, Some(assist.slot)) {
            let mut obj = JsonMap::new();
            obj.insert("time".into(), JsonValue::from(assist.time));
            obj.insert("key".into(), JsonValue::from(assist.key.clone()));
            if assist.ambiguous {
                obj.insert("ambiguous".into(), JsonValue::from(true));
            }
            p.assists_log.push(obj);
        }
    }

    populate_teamfights(entries, &mut teamfights, &reincarnation_deaths, &meta);
    pd.teamfights = teamfights;
    pd
}

fn process_blob_metadata(entries: &[Entry]) -> BlobMetadata {
    let mut meta = BlobMetadata::default();
    let mut seen_hero_unit: HashMap<String, i32> = HashMap::with_capacity(16);

    for e in entries {
        let Some(kind) = e.r#type.as_deref() else {
            continue;
        };
        if kind == "interval" {
            if let (Some(hero_id), Some(slot), Some(unit)) = (e.hero_id, e.slot, e.unit.as_deref())
            {
                if let Some(ending) = unit.strip_prefix("CDOTA_Unit_Hero_") {
                    let prev_unit_slot = seen_hero_unit.get(unit).copied();
                    let prev_hero_slot = meta.hero_id_to_slot.get(&hero_id).copied();
                    if prev_unit_slot == Some(slot) && prev_hero_slot == Some(slot) {
                        continue;
                    }
                    seen_hero_unit.insert(unit.to_string(), slot);
                    let cl1 = format!("npc_dota_hero_{}", ending.to_lowercase());
                    let cl2 = format!("npc_dota_hero{}", camel_to_snake_with_leading(ending));
                    meta.hero_to_slot.insert(cl1, slot);
                    meta.hero_to_slot.insert(cl2, slot);
                    meta.hero_id_to_slot.insert(hero_id, slot);
                }
            }
        } else if kind == "player_slot" {
            if let (Some(k), Some(v)) = (e.key.as_deref(), e.value) {
                if let Ok(slot) = k.parse::<i32>() {
                    meta.slot_to_player_slot.insert(slot, v);
                }
            }
        }
    }
    meta
}

impl BlobBuilder {
    fn precompute_all(&mut self, entries: &[Entry], meta: &BlobMetadata, pd: &mut ParsedData) {
        self.wk_slot = meta.hero_to_slot.get(WK_HERO).copied();

        let mut last_state: HashMap<i32, i32> = HashMap::with_capacity(16);
        let mut dead_since: HashMap<i32, i32> = HashMap::with_capacity(16);
        let mut smoke_open_since: HashMap<i32, i32> = HashMap::with_capacity(16);
        let mut hero_deaths_by_tick: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut death_ticks: HashMap<i32, Vec<i32>> = HashMap::new();
        let mut assist_ticks: Vec<usize> = Vec::with_capacity(256);
        let mut kill_ticks: Vec<usize> = Vec::with_capacity(128);
        let mut gold_adv_time: BTreeMap<i32, i32> = BTreeMap::new();
        let mut xp_adv_time: BTreeMap<i32, i32> = BTreeMap::new();

        for (idx, e) in entries.iter().enumerate() {
            let Some(kind) = e.r#type.as_deref() else {
                continue;
            };
            match kind {
                "interval" => {
                    if let (Some(slot), Some(ls)) = (e.slot, e.life_state) {
                        let prev = last_state.get(&slot).copied();
                        if (prev.is_none() || prev == Some(0)) && ls != 0 {
                            dead_since.insert(slot, e.time);
                        } else if prev.is_some() && prev != Some(0) && ls == 0 {
                            if let Some(start) = dead_since.remove(&slot) {
                                self.dead_windows_by_slot
                                    .entry(slot)
                                    .or_default()
                                    .push([start, e.time]);
                            }
                        }
                        last_state.insert(slot, ls);
                    }
                    if e.time >= 0 && e.time % 60 == 0 {
                        if let Some(slot) = e.slot {
                            if let Some(&pslot) = meta.slot_to_player_slot.get(&slot) {
                                let mut g = e.gold.unwrap_or(0);
                                let mut x = e.xp.unwrap_or(0);
                                if !is_radiant_slot(pslot) {
                                    g = -g;
                                    x = -x;
                                }
                                *gold_adv_time.entry(e.time).or_insert(0) += g;
                                *xp_adv_time.entry(e.time).or_insert(0) += x;
                            }
                        }
                    }
                }
                "DOTA_COMBATLOG_HEAL" => {
                    if let Some(val) = e.value {
                        if e.targethero == Some(true)
                            && !e.targetillusion.unwrap_or(false)
                            && e.targetname.as_deref().is_some_and(|t| !t.is_empty())
                            && e.targetname != e.sourcename
                        {
                            if let Some(src) = e.sourcename.as_deref() {
                                if let Some(&source_slot) = meta.hero_to_slot.get(src) {
                                    *self
                                        .hero_healing_minute_by_slot
                                        .entry(source_slot)
                                        .or_default()
                                        .entry(minute_bucket(e.time))
                                        .or_insert(0) += val;
                                }
                            }
                        }
                    }
                }
                "DOTA_COMBATLOG_GOLD" => {
                    if let (Some(reason), Some(target), Some(val)) =
                        (e.gold_reason, e.targetname.as_deref(), e.value)
                    {
                        if let Some(&slot) = meta.hero_to_slot.get(target) {
                            if reason == GOLD_REASON_DEATH {
                                *self
                                    .death_gold_by_slot
                                    .entry(slot)
                                    .or_default()
                                    .entry(e.time)
                                    .or_insert(0) += val.abs();
                            } else if reason == GOLD_REASON_HERO_KILL {
                                if let Some(&pslot) = meta.slot_to_player_slot.get(&slot) {
                                    let rad = is_radiant_slot(pslot);
                                    *self
                                        .kill_gold_by_team
                                        .entry(rad)
                                        .or_default()
                                        .entry(e.time)
                                        .or_insert(0) += val;
                                }
                            }
                        }
                    }
                }
                "DOTA_COMBATLOG_MODIFIER_ADD" => {
                    if let Some(target) = e.targetname.as_deref() {
                        match e.inflictor.as_deref() {
                            Some(WK_REINCARNATION_MODIFIER) => {
                                if let Some(&slot) = meta.hero_to_slot.get(target) {
                                    self.reincarnation_times_by_slot
                                        .entry(slot)
                                        .or_default()
                                        .push(e.time);
                                }
                            }
                            Some(SMOKE_MODIFIER) => {
                                if let Some(&slot) = meta.hero_to_slot.get(target) {
                                    smoke_open_since.entry(slot).or_insert(e.time);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                "DOTA_COMBATLOG_MODIFIER_REMOVE" => {
                    if let Some(target) = e.targetname.as_deref() {
                        if e.inflictor.as_deref() == Some(SMOKE_MODIFIER) {
                            if let Some(&slot) = meta.hero_to_slot.get(target) {
                                if let Some(start) = smoke_open_since.remove(&slot) {
                                    self.smoke_windows_by_slot
                                        .entry(slot)
                                        .or_default()
                                        .push([start, e.time]);
                                }
                            }
                        }
                    }
                }
                "DOTA_COMBATLOG_BUYBACK" => {
                    if let Some(v) = e.value {
                        self.buyback_times_by_slot
                            .entry(v)
                            .or_default()
                            .push(e.time);
                    }
                }
                "CHAT_MESSAGE_AEGIS" | "CHAT_MESSAGE_AEGIS_STOLEN" => {
                    if let Some(p1) = e.player1 {
                        self.aegis_pickups_by_slot
                            .entry(p1)
                            .or_default()
                            .push([e.time, 0]);
                    }
                }
                "DOTA_COMBATLOG_DEATH" => {
                    if let Some(tick) = e.tick {
                        if !e.targetillusion.unwrap_or(false) {
                            hero_deaths_by_tick.entry(tick).or_default().push(idx);
                        }
                    }
                }
                "assist_tick" => assist_ticks.push(idx),
                "kill_tick" => kill_ticks.push(idx),
                "death_tick" => {
                    if let (Some(tick), Some(slot)) = (e.tick, e.slot) {
                        death_ticks.entry(tick).or_default().push(slot);
                    }
                }
                "game_paused" => {
                    if e.key.as_deref() == Some("pause_duration") {
                        if let Some(dur) = e.value {
                            if dur > 0 {
                                pd.pauses.push(Pause {
                                    time: e.time,
                                    duration: dur,
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        for (slot, start) in smoke_open_since {
            self.smoke_windows_by_slot
                .entry(slot)
                .or_default()
                .push([start, start + SMOKE_MAX_SECONDS]);
        }

        for (k, g) in gold_adv_time {
            pd.radiant_gold_adv.push(g);
            pd.radiant_xp_adv.push(*xp_adv_time.get(&k).unwrap_or(&0));
        }

        self.resolve_assists_and_credited_kills(
            entries,
            &hero_deaths_by_tick,
            &death_ticks,
            &assist_ticks,
            &kill_ticks,
            meta,
        );
    }

    fn resolve_assists_and_credited_kills(
        &mut self,
        entries: &[Entry],
        hero_deaths_by_tick: &HashMap<i32, Vec<usize>>,
        death_ticks: &HashMap<i32, Vec<i32>>,
        assist_ticks: &[usize],
        kill_ticks: &[usize],
        meta: &BlobMetadata,
    ) {
        let mut counted_by_tick: HashMap<i32, Vec<CountedDeath>> =
            HashMap::with_capacity(death_ticks.len());

        for (&tick, slots) in death_ticks {
            let list = counted_by_tick.entry(tick).or_default();
            for &slot in slots {
                let mut cd = CountedDeath {
                    slot,
                    time: None,
                    victim: String::new(),
                    killer_slot: None,
                    listed: Vec::new(),
                    logged_idx: None,
                };
                if let Some(logged_idx) =
                    find_logged_death(entries, hero_deaths_by_tick, tick, slot, meta)
                {
                    let logged = &entries[logged_idx];
                    cd.victim = logged.targetname.clone().unwrap_or_default();
                    cd.time = Some(logged.time);
                    if let Some(src) = logged.sourcename.as_deref() {
                        cd.killer_slot = meta.hero_to_slot.get(src).copied();
                    }
                    if let Some(aslots) = &logged.assist_slots {
                        cd.listed = aslots.clone();
                    }
                    cd.logged_idx = Some(logged_idx);
                } else {
                    for (hero_name, &hslot) in &meta.hero_to_slot {
                        if hslot == slot {
                            cd.victim = hero_name.clone();
                            break;
                        }
                    }
                }
                list.push(cd);
            }
        }

        self.credit_kills_without_hero_attacker(entries, kill_ticks, &counted_by_tick, meta);

        for &a_idx in assist_ticks {
            let inc = &entries[a_idx];
            let (Some(tick), Some(slot), Some(n)) = (inc.tick, inc.slot, inc.value) else {
                continue;
            };
            let Some(deaths) = counted_by_tick.get(&tick) else {
                continue;
            };
            let Some(&pslot) = meta.slot_to_player_slot.get(&slot) else {
                continue;
            };
            if deaths.is_empty() {
                continue;
            }
            let enemies: Vec<&CountedDeath> = deaths
                .iter()
                .filter(|d| {
                    meta.slot_to_player_slot
                        .get(&d.slot)
                        .is_some_and(|&vslot| is_radiant_slot(vslot) != is_radiant_slot(pslot))
                })
                .collect();
            let mut candidates: Vec<&CountedDeath> = if enemies.is_empty() {
                deaths.iter().collect()
            } else {
                enemies
            };

            let n_usize = n.max(0) as usize;
            if candidates.len() > n_usize {
                let not_killed: Vec<&CountedDeath> = candidates
                    .iter()
                    .copied()
                    .filter(|d| d.killer_slot != Some(slot))
                    .collect();
                if not_killed.len() >= n_usize {
                    candidates = not_killed;
                }
            }
            if candidates.len() > n_usize {
                let listed: Vec<&CountedDeath> = candidates
                    .iter()
                    .copied()
                    .filter(|d| d.listed.contains(&slot))
                    .collect();
                if listed.len() >= n_usize {
                    candidates = listed;
                }
            }
            let tied = candidates.len() > n_usize;
            for i in 0..n_usize {
                let ci = i.min(candidates.len() - 1);
                let d = candidates[ci];
                self.assist_log.push(AssistRecord {
                    time: d.time.unwrap_or(inc.time),
                    slot,
                    key: d.victim.clone(),
                    ambiguous: tied,
                });
            }
        }
    }

    fn credit_kills_without_hero_attacker(
        &mut self,
        entries: &[Entry],
        kill_ticks: &[usize],
        counted_by_tick: &HashMap<i32, Vec<CountedDeath>>,
        meta: &BlobMetadata,
    ) {
        let mut by_tick: HashMap<i32, HashMap<i32, i32>> = HashMap::new();
        for &k_idx in kill_ticks {
            let k = &entries[k_idx];
            if let (Some(tick), Some(slot), Some(val)) = (k.tick, k.slot, k.value) {
                *by_tick.entry(tick).or_default().entry(slot).or_insert(0) += val;
            }
        }
        for (tick, counts) in by_tick {
            let Some(deaths) = counted_by_tick.get(&tick) else {
                continue;
            };
            let mut left = counts;
            for d in deaths {
                if let Some(ks) = d.killer_slot {
                    if let Some(rem) = left.get_mut(&ks) {
                        if *rem > 0 {
                            *rem -= 1;
                        }
                    }
                }
            }
            for (killer, remaining) in left {
                let kpslot = meta.slot_to_player_slot.get(&killer).copied();
                for _ in 0..remaining {
                    let pick = deaths.iter().find(|d| {
                        let Some(lidx) = d.logged_idx else {
                            return false;
                        };
                        if d.killer_slot.is_some() || self.credited_killer.contains_key(&lidx) {
                            return false;
                        }
                        match (kpslot, meta.slot_to_player_slot.get(&d.slot).copied()) {
                            (Some(kp), Some(vp)) => is_radiant_slot(vp) != is_radiant_slot(kp),
                            _ => false,
                        }
                    });
                    if let Some(d) = pick {
                        if let Some(lidx) = d.logged_idx {
                            self.credited_killer.insert(lidx, killer);
                        }
                    }
                }
            }
        }
    }

    fn consume_reincarnation_death(&mut self, slot: Option<i32>, t: i32) -> bool {
        let Some(s) = slot else {
            return false;
        };
        if let Some(times) = self.reincarnation_times_by_slot.get(&s) {
            if times.iter().any(|&r| (r - t).abs() <= 3) {
                return true;
            }
        }
        if self.wk_slot == Some(s) {
            if let Some(windows) = self.dead_windows_by_slot.get(&s) {
                for &[start, end] in windows {
                    if start >= t - 1
                        && start <= t + 3
                        && end - start <= WK_REVIVE_MAX_SECONDS
                        && !self.has_buyback_between(s, start, end)
                    {
                        return true;
                    }
                }
            }
        }
        if let Some(pickups) = self.aegis_pickups_by_slot.get_mut(&s) {
            for p in pickups.iter_mut() {
                if p[1] == 0 && t >= p[0] && t <= p[0] + AEGIS_EXPIRY_SECONDS {
                    p[1] = 1;
                    return true;
                }
            }
        }
        false
    }

    fn has_buyback_between(&self, slot: i32, from: i32, to: i32) -> bool {
        self.buyback_times_by_slot
            .get(&slot)
            .is_some_and(|ts| ts.iter().any(|&t| t >= from && t <= to))
    }

    fn was_smoked(&self, slot: Option<i32>, t: i32) -> bool {
        let Some(s) = slot else {
            return false;
        };
        self.smoke_windows_by_slot.get(&s).is_some_and(|ws| {
            ws.iter()
                .any(|&[start, end]| t >= start && t <= end + SMOKE_LINGER_SECONDS)
        })
    }

    fn lookup_death_gold(&mut self, slot: Option<i32>, t: i32) -> i32 {
        let Some(s) = slot else {
            return 0;
        };
        let Some(by_time) = self.death_gold_by_slot.get_mut(&s) else {
            return 0;
        };
        for dt in DT_OFFSETS {
            if let Some(v) = by_time.remove(&(t + dt)) {
                return v;
            }
        }
        0
    }

    fn lookup_kill_gold(&mut self, receiving_rad: Option<bool>, t: i32, pd: &mut ParsedData) -> i32 {
        let Some(rad) = receiving_rad else {
            return 0;
        };
        let prefix = if rad { "true:" } else { "false:" };
        if let Some(by_time) = self.kill_gold_by_team.get_mut(&rad) {
            for dt in DT_OFFSETS {
                if let Some(v) = by_time.remove(&(t + dt)) {
                    self.last_kill_gold_key = Some(format!("{prefix}{}", t + dt));
                    return v;
                }
            }
        }
        for dt in DT_OFFSETS {
            let k = format!("{prefix}{}", t + dt);
            if let Some(&(p_idx, d_idx)) = self.kill_gold_taken_by.get(&k) {
                if let Some(obj) = pd.players[p_idx].deaths_log.get_mut(d_idx) {
                    obj.insert("gold_fed_shared".into(), JsonValue::from(true));
                }
                self.shared_gold_fed = true;
                break;
            }
        }
        0
    }

    fn lookup_time_dead(&self, slot: Option<i32>, t: i32) -> Option<i32> {
        let s = slot?;
        let windows = self.dead_windows_by_slot.get(&s)?;
        for &[start, end] in windows {
            if start >= t - 1 && start <= t + 3 {
                return Some(end - start);
            }
        }
        None
    }

    fn greevils_greed(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let Some(stack) = e.greevils_greed_stack else {
            return;
        };
        let Some(&alch_slot) = meta.hero_to_slot.get("npc_dota_hero_alchemist") else {
            return;
        };
        if let Some(p) = get_player_mut(pd, Some(alch_slot)) {
            let gold_stack = (stack * 3).min(18);
            let perf = p.performance_others.get_or_insert_with(OrderedMap::default);
            *perf.entry("greevils_greed_gold".into()).or_insert(0) += 3 + gold_stack;
        }
    }

    fn handle_damage(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let unit = e.sourcename.as_deref().unwrap_or("");
        let key = compute_illusion_string(e.targetname.as_deref(), e.targetillusion);
        let inflictor = translate_map_key(e.inflictor.as_deref());
        let val = e.value.unwrap_or(1);

        let damage_slot = e.slot.or_else(|| meta.hero_to_slot.get(unit).copied());
        if let Some(dp) = get_player_mut(pd, damage_slot) {
            *dp.damage.entry(key.clone()).or_insert(0) += val;
        }

        if e.targethero == Some(true) && !e.targetillusion.unwrap_or(false) {
            let target_slot = meta.hero_to_slot.get(&key).copied();
            if let Some(tp) = get_player_mut(pd, target_slot) {
                *tp.damage_taken.entry(unit.to_string()).or_insert(0) += val;
            }
            let unit_slot = meta.hero_to_slot.get(unit).copied();
            if let Some(up) = get_player_mut(pd, unit_slot) {
                let ev_val = e.value.unwrap_or(0);
                add_nested_map_int(
                    &mut up.damage_targets,
                    &inflictor,
                    &translate_map_key(e.targetname.as_deref()),
                    ev_val,
                );
                *up.hero_hits.entry(inflictor.clone()).or_insert(0) += 1;
            }
            if key != unit {
                if let Some(up) = get_player_mut(pd, unit_slot) {
                    *up.damage_inflictor.entry(inflictor.clone()).or_insert(0) += val;
                    if let Some(ev_v) = e.value {
                        if up.max_hero_hit.value.is_none_or(|cur| ev_v > cur) {
                            let mut mh = Entry::new(e.time);
                            mh.r#type = Some("max_hero_hit".into());
                            mh.max = Some(true);
                            let tr = translate_string(e.inflictor.as_deref());
                            if !tr.is_empty() {
                                mh.inflictor = Some(tr);
                            }
                            mh.unit = Some(unit.to_string());
                            mh.key = Some(key.clone());
                            mh.value = Some(ev_v);
                            mh.slot = unit_slot;
                            if let Some(us) = unit_slot {
                                mh.player_slot = meta.slot_to_player_slot.get(&us).copied();
                            }
                            up.max_hero_hit = mh;
                        }
                    }
                }
                if unit.contains("npc_dota_hero_") {
                    if let Some(tp) = get_player_mut(pd, target_slot) {
                        *tp.damage_inflictor_received.entry(inflictor).or_insert(0) += val;
                    }
                }
            }
        }
    }

    fn handle_heal(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let slot = e.slot.or_else(|| {
            e.sourcename
                .as_deref()
                .and_then(|s| meta.hero_to_slot.get(s).copied())
        });
        if let Some(p) = get_player_mut(pd, slot) {
            let key = compute_illusion_string(e.targetname.as_deref(), e.targetillusion);
            let val = e.value.unwrap_or(1);
            *p.healing.entry(key).or_insert(0) += val;
        }
    }

    fn handle_death(
        &mut self,
        idx: usize,
        e: &Entry,
        pd: &mut ParsedData,
        meta: &BlobMetadata,
    ) -> DeathOutcome {
        let unit = e.sourcename.as_deref().unwrap_or("");
        let target = e.targetname.as_deref().unwrap_or("");
        let key = compute_illusion_string(e.targetname.as_deref(), e.targetillusion);

        if target.contains("_tower")
            || target.contains("_rax_")
            || target.contains("_healers")
            || target.contains("_fort")
        {
            let mut bk = Entry::new(e.time);
            bk.r#type = Some("building_kill".into());
            bk.unit = Some(unit.to_string());
            bk.key = Some(key.clone());
            if let Some(&s) = meta.hero_to_slot.get(unit) {
                bk.slot = Some(s);
                bk.player_slot = meta.slot_to_player_slot.get(&s).copied();
            }
            pd.objectives.push(bk);
        }

        let victim_slot = meta.hero_to_slot.get(&key).copied();
        if self.consume_reincarnation_death(victim_slot, e.time) {
            return DeathOutcome::Reincarnation;
        }

        let suicide = e.attackername.as_deref().is_some_and(|a| !a.is_empty() && a == key)
            && !e.attackerillusion.unwrap_or(false);

        if e.targethero == Some(true) && !e.targetillusion.unwrap_or(false) {
            let recv_rad = victim_slot
                .and_then(|vs| meta.slot_to_player_slot.get(&vs).copied())
                .map(|vps| !is_radiant_slot(vps));
            let gold_lost = self.lookup_death_gold(victim_slot, e.time);
            self.last_kill_gold_key = None;
            self.shared_gold_fed = false;
            let gold_fed = if suicide {
                0
            } else {
                self.lookup_kill_gold(recv_rad, e.time, pd)
            };
            let time_dead = self.lookup_time_dead(victim_slot, e.time);

            let mut obj = JsonMap::new();
            obj.insert("time".into(), JsonValue::from(e.time));
            obj.insert("key".into(), JsonValue::from(unit));
            obj.insert("gold_lost".into(), JsonValue::from(gold_lost));
            obj.insert("gold_fed".into(), JsonValue::from(gold_fed));
            if self.shared_gold_fed {
                obj.insert("gold_fed_shared".into(), JsonValue::from(true));
            }
            if let Some(td) = time_dead {
                obj.insert("time_dead".into(), JsonValue::from(td));
            }
            if let Some(vs) = victim_slot {
                if (0..10).contains(&vs) {
                    let p_idx = vs as usize;
                    let d_idx = pd.players[p_idx].deaths_log.len();
                    pd.players[p_idx].deaths_log.push(obj);
                    if let Some(lkg) = self.last_kill_gold_key.take() {
                        self.kill_gold_taken_by.insert(lkg, (p_idx, d_idx));
                    }
                }
            }
        }

        if suicide {
            return DeathOutcome::Normal;
        }

        if e.targethero == Some(true)
            && !e.targetillusion.unwrap_or(false)
            && key.starts_with("npc_dota_hero_")
        {
            let killer_slot = meta
                .hero_to_slot
                .get(unit)
                .copied()
                .or_else(|| self.credited_killer.get(&idx).copied());
            if let Some(kp) = get_player_mut(pd, killer_slot) {
                let mut kill_obj = JsonMap::new();
                kill_obj.insert("time".into(), JsonValue::from(e.time));
                kill_obj.insert("key".into(), JsonValue::from(key.clone()));
                if let Some(td) = e.tracked_death {
                    kill_obj.insert("tracked_death".into(), JsonValue::from(td));
                    if let Some(ts) = &e.tracked_sourcename {
                        kill_obj.insert("tracked_sourcename".into(), JsonValue::from(ts.clone()));
                    }
                }
                if self.was_smoked(killer_slot, e.time) {
                    kill_obj.insert("smoke".into(), JsonValue::from(true));
                }
                kp.kills_log.push(kill_obj);
            }
            if let Some(vp) = get_player_mut(pd, victim_slot) {
                *vp.killed_by.entry(unit.to_string()).or_insert(0) += 1;
            }
        }

        let killed_slot = e.slot.or_else(|| meta.hero_to_slot.get(unit).copied());
        if let Some(kp) = get_player_mut(pd, killed_slot) {
            *kp.killed.entry(key).or_insert(0) += 1;
            self.greevils_greed(e, pd, meta);
        }

        if e.targethero == Some(true) && e.targetillusion == Some(false) {
            DeathOutcome::TeamfightHero
        } else {
            DeathOutcome::Normal
        }
    }

    fn handle_ability(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let Some(att) = e.attackername.as_deref() else {
            return;
        };
        let Some(&slot) = meta.hero_to_slot.get(att) else {
            return;
        };
        let Some(p) = get_player_mut(pd, Some(slot)) else {
            return;
        };
        let inflictor = translate_map_key(e.inflictor.as_deref());
        *p.ability_uses.entry(inflictor.clone()).or_insert(0) += 1;
        if e.targethero == Some(true) && !e.targetillusion.unwrap_or(false) {
            add_nested_map_int(
                &mut p.ability_targets,
                &inflictor,
                &translate_map_key(e.targetname.as_deref()),
                1,
            );
        }
    }

    fn handle_ability_level(&self, e: &Entry, meta: &mut BlobMetadata) {
        let Some(lvl) = e.abilitylevel else {
            return;
        };
        let target = e.targetname.clone().unwrap_or_default();
        meta.ability_levels
            .entry(target)
            .or_default()
            .insert(translate_map_key(e.valuename.as_deref()), lvl);
    }

    fn handle_item_use(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        if let Some(att) = e.attackername.as_deref() {
            if let Some(&slot) = meta.hero_to_slot.get(att) {
                if let Some(p) = get_player_mut(pd, Some(slot)) {
                    *p.item_uses
                        .entry(translate_map_key(e.inflictor.as_deref()))
                        .or_insert(0) += 1;
                }
            }
        }
    }

    fn handle_gold(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        if let Some(target) = e.targetname.as_deref() {
            if let Some(&slot) = meta.hero_to_slot.get(target) {
                if let Some(p) = get_player_mut(pd, Some(slot)) {
                    let key = e
                        .gold_reason
                        .map(|r| r.to_string())
                        .unwrap_or_else(|| "null".into());
                    *p.gold_reasons.entry(key).or_insert(0) += e.value.unwrap_or(1);
                }
            }
        }
    }

    fn handle_xp(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        if let Some(target) = e.targetname.as_deref() {
            if let Some(&slot) = meta.hero_to_slot.get(target) {
                if let Some(p) = get_player_mut(pd, Some(slot)) {
                    let key = e
                        .xp_reason
                        .map(|r| r.to_string())
                        .unwrap_or_else(|| "null".into());
                    *p.xp_reasons.entry(key).or_insert(0) += e.value.unwrap_or(1);
                }
            }
        }
    }

    fn handle_purchase(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let Some(target) = e.targetname.as_deref() else {
            return;
        };
        let Some(&slot) = meta.hero_to_slot.get(target) else {
            return;
        };
        let Some(p) = get_player_mut(pd, Some(slot)) else {
            return;
        };
        let key = translate_string(e.valuename.as_deref());
        let map_key = if key.is_empty() {
            "null".to_string()
        } else {
            key.clone()
        };
        *p.purchase.entry(map_key).or_insert(0) += 1;
        if !key.is_empty() && !key.starts_with("recipe_") {
            let mut obj = JsonMap::new();
            obj.insert("time".into(), JsonValue::from(e.time));
            obj.insert("key".into(), JsonValue::from(key.clone()));
            let max_charges = if key == "tango" { 3 } else { 1 };
            if let Some(ch) = e.charges {
                if ch > max_charges {
                    obj.insert("charges".into(), JsonValue::from(ch));
                }
            }
            p.purchase_log.push(obj);
        }
    }

    fn handle_buyback(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        if let Some(p) = get_player_mut(pd, e.value) {
            let mut bb = Entry::new(e.time);
            bb.slot = e.value;
            bb.r#type = Some("buyback_log".into());
            if let Some(v) = e.value {
                bb.player_slot = meta.slot_to_player_slot.get(&v).copied();
            }
            p.buyback_log.push(bb);
        }
    }

    fn handle_multikill(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        if let (Some(att), Some(val)) = (e.attackername.as_deref(), e.value) {
            if let Some(&slot) = meta.hero_to_slot.get(att) {
                if let Some(p) = get_player_mut(pd, Some(slot)) {
                    *p.multi_kills.entry(val.to_string()).or_insert(0) += 1;
                }
            }
        }
    }

    fn handle_killstreak(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        if let (Some(att), Some(val)) = (e.attackername.as_deref(), e.value) {
            if let Some(&slot) = meta.hero_to_slot.get(att) {
                if let Some(p) = get_player_mut(pd, Some(slot)) {
                    *p.kill_streaks.entry(val.to_string()).or_insert(0) += 1;
                }
            }
        }
    }

    fn handle_rune_pickup(&self, e: &Entry, pd: &mut ParsedData) {
        if let (Some(p), Some(val)) = (get_player_mut(pd, e.player1), e.value) {
            let key = val.to_string();
            *p.runes.entry(key.clone()).or_insert(0) += 1;
            let mut obj = JsonMap::new();
            obj.insert("time".into(), JsonValue::from(e.time));
            obj.insert("key".into(), JsonValue::from(key));
            p.runes_log.push(obj);
        }
    }

    fn handle_connection(
        &self,
        e: &Entry,
        pd: &mut ParsedData,
        meta: &BlobMetadata,
        event: &str,
    ) {
        if let Some(p) = get_player_mut(pd, e.player1) {
            let mut conn = Entry::new(e.time);
            conn.r#type = Some("connection_log".into());
            conn.slot = e.player1;
            conn.event = Some(event.into());
            if let Some(p1) = e.player1 {
                conn.player_slot = meta.slot_to_player_slot.get(&p1).copied();
            }
            p.connection_log.push(conn);
        }
    }

    fn handle_firstblood(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let mut fb = Entry::new(e.time);
        fb.r#type = e.r#type.clone();
        fb.slot = e.player1;
        if let Some(p1) = e.player1 {
            fb.player_slot = meta.slot_to_player_slot.get(&p1).copied();
        }
        fb.key = Some(
            e.player2
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".into()),
        );
        pd.objectives.push(fb);
    }

    fn handle_aegis_event(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let mut ae = Entry::new(e.time);
        ae.r#type = e.r#type.clone();
        ae.slot = e.player1;
        if let Some(p1) = e.player1 {
            ae.player_slot = meta.slot_to_player_slot.get(&p1).copied();
        }
        pd.objectives.push(ae);
    }

    fn handle_roshan_kill(&self, e: &Entry, pd: &mut ParsedData) {
        let mut rk = Entry::new(e.time);
        rk.r#type = e.r#type.clone();
        rk.team = e.player1;
        pd.objectives.push(rk);
    }

    fn handle_miniboss_kill(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let mut mb = Entry::new(e.time);
        mb.r#type = e.r#type.clone();
        mb.slot = e.player1;
        mb.team = e.value;
        if let Some(p1) = e.player1 {
            mb.player_slot = meta.slot_to_player_slot.get(&p1).copied();
        }
        pd.objectives.push(mb);
    }

    fn handle_courier_lost(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let (team, killer) = if e.player2.is_none() {
            (e.player1, None)
        } else {
            let k = match e.player1 {
                Some(p1) if p1 > -1 => meta.slot_to_player_slot.get(&p1).copied(),
                Some(-1) => Some(-1),
                _ => None,
            };
            (e.player2, k)
        };
        let mut cl = Entry::new(e.time);
        cl.r#type = e.r#type.clone();
        cl.value = e.value;
        cl.killer = killer;
        cl.team = team;
        pd.objectives.push(cl);
    }

    fn handle_ward_placed(
        &self,
        e: &Entry,
        pd: &mut ParsedData,
        meta: &BlobMetadata,
        is_obs: bool,
    ) {
        let slot = e.slot.or_else(|| {
            e.unit
                .as_deref()
                .and_then(|u| meta.hero_to_slot.get(u).copied())
        });
        let Some(p) = get_player_mut(pd, slot) else {
            return;
        };
        if let (Some(x), Some(y)) = (e.x, e.y) {
            let pos_map = if is_obs { &mut p.obs } else { &mut p.sen };
            if let Some(k) = e.key.as_deref().filter(|s| !s.is_empty()) {
                if let Ok(coords) = serde_json::from_str::<[i32; 2]>(k) {
                    add_pos_data(pos_map, coords[0], coords[1]);
                }
            } else {
                add_pos_data(
                    pos_map,
                    round_f32(round_coord(x)),
                    round_f32(round_coord(y)),
                );
            }
        }
        let mut log_entry = copy_for_expand(e, meta);
        if is_obs {
            log_entry.r#type = Some("obs_log".into());
            p.obs_log.push(log_entry);
        } else {
            log_entry.r#type = Some("sen_log".into());
            p.sen_log.push(log_entry);
        }
    }

    fn handle_ward_left(
        &self,
        e: &Entry,
        pd: &mut ParsedData,
        meta: &BlobMetadata,
        is_obs: bool,
    ) {
        let slot = e.slot.or_else(|| {
            e.unit
                .as_deref()
                .and_then(|u| meta.hero_to_slot.get(u).copied())
        });
        let Some(p) = get_player_mut(pd, slot) else {
            return;
        };
        let mut log_entry = copy_for_expand(e, meta);
        if is_obs {
            log_entry.r#type = Some("obs_left_log".into());
            p.obs_left_log.push(log_entry);
        } else {
            log_entry.r#type = Some("sen_left_log".into());
            p.sen_left_log.push(log_entry);
        }
    }

    fn handle_neutral_token(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let slot = e.slot.or_else(|| {
            e.unit
                .as_deref()
                .and_then(|u| meta.hero_to_slot.get(u).copied())
        });
        if let Some(p) = get_player_mut(pd, slot) {
            let mut obj = JsonMap::new();
            obj.insert("time".into(), JsonValue::from(e.time));
            obj.insert(
                "key".into(),
                JsonValue::from(e.key.clone().unwrap_or_default()),
            );
            p.neutral_tokens_log.push(obj);
        }
    }

    fn handle_neutral_item_history(&self, e: &Entry, pd: &mut ParsedData, meta: &BlobMetadata) {
        let slot = e.slot.or_else(|| {
            e.unit
                .as_deref()
                .and_then(|u| meta.hero_to_slot.get(u).copied())
        });
        let Some(p) = get_player_mut(pd, slot) else {
            return;
        };
        let raw = e.key.as_deref().unwrap_or("");
        let mut item_name = camel_to_snake_with_leading(raw)
            .replace("__", "_")
            .trim_start_matches('_')
            .to_string();
        if item_name == "enhancement_timelss" {
            item_name = "enhancement_timeless".into();
        }
        let existing_idx = p
            .neutral_item_history
            .iter()
            .position(|obj| obj.get("time").and_then(|v| v.as_i64()) == Some(e.time as i64));
        let obj = if let Some(i) = existing_idx {
            &mut p.neutral_item_history[i]
        } else {
            let mut m = JsonMap::new();
            m.insert("time".into(), JsonValue::from(e.time));
            p.neutral_item_history.push(m);
            p.neutral_item_history.last_mut().unwrap()
        };
        if e.is_neutral_active_drop == Some(true) {
            obj.insert("item_neutral".into(), JsonValue::from(item_name.clone()));
        }
        if e.is_neutral_passive_drop == Some(true) {
            obj.insert(
                "item_neutral_enhancement".into(),
                JsonValue::from(item_name),
            );
        }
    }

    fn handle_interval(&mut self, e: &Entry, pd: &mut ParsedData) {
        if e.time >= 0 {
            if let Some(p) = get_player_mut(pd, e.slot) {
                p.stuns = e.stuns;
                let ls_key = e
                    .life_state
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "null".into());
                *p.life_state.entry(ls_key).or_insert(0) += 1;
                p.obs_placed = e.obs_placed;
                p.sen_placed = e.sen_placed;
                p.creeps_stacked = e.creeps_stacked;
                p.camps_stacked = e.camps_stacked;
                p.rune_pickups = e.rune_pickups;
                p.randomed = e.randomed;
                p.repicked = e.repicked;
                p.pred_vict = e.pred_vict;
                p.firstblood_claimed = e.firstblood_claimed;
                p.teamfight_participation = e.teamfight_participation;
                p.towers_killed = e.towers_killed;
                p.roshans_killed = e.roshans_killed;
                p.observers_placed = e.observers_placed;
            }
            if e.time % 60 == 0 {
                if let Some(slot) = e.slot {
                    let minute_idx = e.time / 60;
                    let mut heal_cum = *self.hero_healing_cum_by_slot.get(&slot).unwrap_or(&0);
                    if let Some(hm) = self.hero_healing_minute_by_slot.get(&slot) {
                        heal_cum += *hm.get(&minute_idx).unwrap_or(&0);
                    }
                    self.hero_healing_cum_by_slot.insert(slot, heal_cum);
                    if let Some(p) = get_player_mut(pd, Some(slot)) {
                        p.times.push(e.time);
                        p.gold_t.push(e.gold.unwrap_or(0));
                        p.xp_t.push(e.xp.unwrap_or(0));
                        p.lh_t.push(e.lh.unwrap_or(0));
                        p.dn_t.push(e.denies.unwrap_or(0));
                        if let Some(nw) = e.networth {
                            p.networth_t.push(nw);
                        }
                        if let Some(cs) = e.camps_stacked {
                            p.camps_stacked_t.push(cs);
                        }
                        if let Some(td) = e.tower_damage {
                            p.tower_damage_t.push(td);
                        }
                        if let Some(hd) = e.hero_damage {
                            p.hero_damage_t.push(hd);
                        }
                        p.hero_healing_t.push(heal_cum);
                    }
                }
            }
        }
        if e.time <= 600 {
            if let (Some(x), Some(y)) = (e.x, e.y) {
                if let Some(p) = get_player_mut(pd, e.slot) {
                    let (rx, ry) = if e.time >= 0 {
                        (round_coord(x), round_coord(y))
                    } else {
                        (x, y)
                    };
                    add_pos_data(&mut p.lane_pos, round_f32(rx), round_f32(ry));
                }
            }
        }
    }
}

fn populate_teamfights(
    entries: &[Entry],
    teamfights: &mut [Teamfight],
    reincarnation_deaths: &HashSet<usize>,
    meta: &BlobMetadata,
) {
    if teamfights.is_empty() {
        return;
    }
    let mut min_start = i32::MAX;
    let mut max_end = i32::MIN;
    for tf in teamfights.iter() {
        if tf.start < min_start {
            min_start = tf.start;
        }
        if let Some(end) = tf.end {
            if end > max_end {
                max_end = end;
            }
        }
    }

    let mut interval_state: HashMap<i32, [Option<usize>; 10]> = HashMap::new();
    for (idx, e) in entries.iter().enumerate() {
        if e.r#type.as_deref() == Some("interval")
            && e.time >= 0
            && e.time >= min_start
            && e.time <= max_end
            && is_in_any_teamfight(e.time, teamfights)
        {
            let slot = e.slot.or_else(|| {
                e.unit
                    .as_deref()
                    .and_then(|u| meta.hero_to_slot.get(u).copied())
            });
            if let Some(s) = slot {
                if (0..10).contains(&s) {
                    let arr = interval_state.entry(e.time).or_insert([None; 10]);
                    arr[s as usize] = Some(idx);
                }
            }
        }
    }

    for tf in teamfights.iter_mut() {
        let Some(end) = tf.end else {
            continue;
        };
        if let (Some(start_slots), Some(end_slots)) =
            (interval_state.get(&tf.start), interval_state.get(&end))
        {
            for i in 0..10 {
                if let (Some(si), Some(ei)) = (start_slots[i], end_slots[i]) {
                    tf.players[i].xp_start = entries[si].xp;
                    tf.players[i].xp_end = entries[ei].xp;
                }
            }
        }
    }

    for (idx, e) in entries.iter().enumerate() {
        if e.time < min_start || e.time > max_end {
            continue;
        }
        let Some(kind) = e.r#type.as_deref() else {
            continue;
        };
        match kind {
            "DOTA_COMBATLOG_DEATH" => {
                if e.targethero != Some(true) || e.targetillusion == Some(true) {
                    continue;
                }
                if reincarnation_deaths.contains(&idx) {
                    continue;
                }
                let key = compute_illusion_string(e.targetname.as_deref(), e.targetillusion);
                if e.attackername.as_deref().is_some_and(|a| !a.is_empty() && a == key)
                    && !e.attackerillusion.unwrap_or(false)
                {
                    continue;
                }
                let killer_slot = e.slot.or_else(|| {
                    e.sourcename
                        .as_deref()
                        .and_then(|s| meta.hero_to_slot.get(s).copied())
                });
                let victim_slot = meta.hero_to_slot.get(&key).copied();
                let interval_entry = victim_slot.and_then(|vs| {
                    if (0..10).contains(&vs) {
                        interval_state
                            .get(&e.time)
                            .and_then(|arr| arr[vs as usize])
                            .map(|i| &entries[i])
                    } else {
                        None
                    }
                });
                for tf in teamfights.iter_mut() {
                    if tf.end.is_some_and(|end| e.time >= tf.start && e.time <= end) {
                        if let Some(ks) = killer_slot {
                            if (0..10).contains(&ks) {
                                *tf.players[ks as usize].killed.entry(key.clone()).or_insert(0) += 1;
                            }
                        }
                        if let (Some(vs), Some(ie)) = (victim_slot, interval_entry) {
                            if let (Some(x), Some(y)) = (ie.x, ie.y) {
                                let rx = round_f32(round_coord(x));
                                let ry = round_f32(round_coord(y));
                                add_pos_data(&mut tf.players[vs as usize].deaths_pos, rx, ry);
                                tf.players[vs as usize].deaths += 1;
                            }
                        }
                    }
                }
            }
            "DOTA_COMBATLOG_BUYBACK" => {
                if let Some(v) = e.value {
                    if (0..10).contains(&v) {
                        for tf in teamfights.iter_mut() {
                            if tf.end.is_some_and(|end| e.time >= tf.start && e.time <= end) {
                                tf.players[v as usize].buybacks += 1;
                            }
                        }
                    }
                }
            }
            "DOTA_COMBATLOG_DAMAGE" => {
                if e.targethero == Some(true) && !e.targetillusion.unwrap_or(false) {
                    if let Some(val) = e.value {
                        let slot = e.slot.or_else(|| {
                            e.sourcename
                                .as_deref()
                                .and_then(|s| meta.hero_to_slot.get(s).copied())
                        });
                        if let Some(s) = slot {
                            if (0..10).contains(&s) {
                                for tf in teamfights.iter_mut() {
                                    if tf.end.is_some_and(|end| e.time >= tf.start && e.time <= end)
                                    {
                                        tf.players[s as usize].damage += val;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "DOTA_COMBATLOG_HEAL" => {
                if e.targethero == Some(true) && !e.targetillusion.unwrap_or(false) {
                    if let Some(val) = e.value {
                        let slot = e.slot.or_else(|| {
                            e.sourcename
                                .as_deref()
                                .and_then(|s| meta.hero_to_slot.get(s).copied())
                        });
                        if let Some(s) = slot {
                            if (0..10).contains(&s) {
                                for tf in teamfights.iter_mut() {
                                    if tf.end.is_some_and(|end| e.time >= tf.start && e.time <= end)
                                    {
                                        tf.players[s as usize].healing += val;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "DOTA_COMBATLOG_GOLD" => {
                if let (Some(target), Some(val)) = (e.targetname.as_deref(), e.value) {
                    if let Some(&slot) = meta.hero_to_slot.get(target) {
                        if (0..10).contains(&slot) {
                            for tf in teamfights.iter_mut() {
                                if tf.end.is_some_and(|end| e.time >= tf.start && e.time <= end) {
                                    tf.players[slot as usize].gold_delta += val;
                                }
                            }
                        }
                    }
                }
            }
            "DOTA_COMBATLOG_XP" => {
                if let (Some(target), Some(val)) = (e.targetname.as_deref(), e.value) {
                    if let Some(&slot) = meta.hero_to_slot.get(target) {
                        if (0..10).contains(&slot) {
                            for tf in teamfights.iter_mut() {
                                if tf.end.is_some_and(|end| e.time >= tf.start && e.time <= end) {
                                    tf.players[slot as usize].xp_delta += val;
                                }
                            }
                        }
                    }
                }
            }
            "DOTA_COMBATLOG_ABILITY" => {
                if let Some(att) = e.attackername.as_deref() {
                    if let Some(&slot) = meta.hero_to_slot.get(att) {
                        if let Some(&pslot) = meta.slot_to_player_slot.get(&slot) {
                            let c_slot = pslot % (128 - 5);
                            if (0..10).contains(&c_slot) {
                                let ab_key = translate_map_key(e.inflictor.as_deref());
                                for tf in teamfights.iter_mut() {
                                    if tf.end.is_some_and(|end| e.time >= tf.start && e.time <= end)
                                    {
                                        *tf.players[c_slot as usize]
                                            .ability_uses
                                            .entry(ab_key.clone())
                                            .or_insert(0) += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "DOTA_COMBATLOG_ITEM" => {
                if let Some(att) = e.attackername.as_deref() {
                    if let Some(&slot) = meta.hero_to_slot.get(att) {
                        if let Some(&pslot) = meta.slot_to_player_slot.get(&slot) {
                            let c_slot = pslot % (128 - 5);
                            if (0..10).contains(&c_slot) {
                                let item_key = translate_map_key(e.inflictor.as_deref());
                                for tf in teamfights.iter_mut() {
                                    if tf.end.is_some_and(|end| e.time >= tf.start && e.time <= end)
                                    {
                                        *tf.players[c_slot as usize]
                                            .item_uses
                                            .entry(item_key.clone())
                                            .or_insert(0) += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn find_logged_death(
    entries: &[Entry],
    hero_deaths_by_tick: &HashMap<i32, Vec<usize>>,
    tick: i32,
    slot: i32,
    meta: &BlobMetadata,
) -> Option<usize> {
    for offset in LOGGED_DEATH_OFFSETS {
        let Some(logged_list) = hero_deaths_by_tick.get(&(tick - offset)) else {
            continue;
        };
        let mut match_idx: Option<usize> = None;
        for &idx in logged_list {
            let e = &entries[idx];
            if let Some(target) = e.targetname.as_deref() {
                if meta.hero_to_slot.get(target) == Some(&slot) {
                    if let Some(prev_idx) = match_idx {
                        let m = &entries[prev_idx];
                        if e.targetname == m.sourcename && e.targetname != e.sourcename {
                            match_idx = Some(idx);
                        }
                    } else {
                        match_idx = Some(idx);
                    }
                }
            }
        }
        if match_idx.is_some() {
            return match_idx;
        }
    }
    None
}

fn is_in_any_teamfight(t: i32, teamfights: &[Teamfight]) -> bool {
    teamfights
        .iter()
        .any(|tf| tf.end.is_some_and(|end| t >= tf.start && t <= end))
}

fn copy_for_expand(e: &Entry, meta: &BlobMetadata) -> Entry {
    let mut cp = e.clone();
    if let Some(x) = cp.x {
        cp.x = Some(round_coord(x));
    }
    if let Some(y) = cp.y {
        cp.y = Some(round_coord(y));
    }
    if let Some(z) = cp.z {
        cp.z = Some(round_coord(z));
    }
    if cp.key.as_deref().is_none_or(|k| k.is_empty()) {
        if let (Some(x), Some(y)) = (cp.x, cp.y) {
            cp.key = Some(format!("[{},{}]", round_f32(x), round_f32(y)));
        }
    }
    let slot = cp.slot.or_else(|| {
        cp.unit
            .as_deref()
            .and_then(|u| meta.hero_to_slot.get(u).copied())
    });
    cp.slot = slot;
    if let Some(s) = slot {
        cp.player_slot = meta.slot_to_player_slot.get(&s).copied();
    }
    cp
}

fn get_player_mut(pd: &mut ParsedData, slot: Option<i32>) -> Option<&mut PlayerData> {
    let s = slot?;
    if s < 0 || (s as usize) >= pd.players.len() {
        return None;
    }
    Some(&mut pd.players[s as usize])
}

fn add_pos_data(target: &mut OrderedMap<String, OrderedMap<String, i32>>, x: i32, y: i32) {
    add_nested_map_int(target, &x.to_string(), &y.to_string(), 1);
}

fn add_nested_map_int(
    m: &mut OrderedMap<String, OrderedMap<String, i32>>,
    outer: &str,
    inner: &str,
    delta: i32,
) {
    if let Some(inner_map) = m.get_mut(outer) {
        if let Some(v) = inner_map.get_mut(inner) {
            *v += delta;
            return;
        }
        inner_map.insert(inner.to_string(), delta);
        return;
    }
    let mut inner_map = OrderedMap::default();
    inner_map.insert(inner.to_string(), delta);
    m.insert(outer.to_string(), inner_map);
}

#[inline]
fn minute_bucket(t: i32) -> i32 {
    let b = ((t as f64) / 60.0).ceil() as i32;
    b.max(0)
}

#[inline]
fn is_radiant_slot(pslot: i32) -> bool {
    pslot < 128
}

#[inline]
fn round_f32(v: f32) -> i32 {
    (v as f64 + 0.5).floor() as i32
}

#[inline]
fn round_coord(v: f32) -> f32 {
    (((v as f64) * 10.0).round() / 10.0) as f32
}

fn translate_string(input: Option<&str>) -> String {
    match input {
        None | Some("") | Some("dota_unknown") => String::new(),
        Some(s) => s.strip_prefix("item_").unwrap_or(s).to_string(),
    }
}

fn translate_map_key(input: Option<&str>) -> String {
    let s = translate_string(input);
    if s.is_empty() {
        "null".into()
    } else {
        s
    }
}

fn compute_illusion_string(input: Option<&str>, is_illusion: Option<bool>) -> String {
    let s = input.unwrap_or("");
    if is_illusion == Some(true) {
        format!("illusion_{s}")
    } else if s.is_empty() {
        "null".into()
    } else {
        s.to_string()
    }
}

fn camel_to_snake_with_leading(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        if ch.is_uppercase() {
            out.push('_');
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        } else {
            out.push(ch);
        }
    }
    out
}
