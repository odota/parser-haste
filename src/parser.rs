use std::collections::VecDeque;
use std::io::{BufWriter, Read, Write};
use std::time::Instant;

use anyhow::{Result, bail};
use hashbrown::HashMap;
use haste::demostream::CmdHeader;
use haste::entities::{DeltaHeader, Entity, ehandle_to_index, fkey_from_path, is_ehandle_valid};
use haste::fxhash;
use haste::parser::{Context, Parser, Visitor};
use haste::valveprotos::common::{
    CDemoClassInfo, CDemoFileInfo, CDemoSendTables, CMsgSource1LegacyGameEvent,
    CMsgSource1LegacyGameEventList, CnetMsgTick,
    CsvcMsgFlattenedSerializer, CsvcMsgServerInfo, EBaseGameEvents, EBaseUserMessages,
    EDemoCommands, NetMessages, SvcMessages,
};
use haste::valveprotos::dota2::{
    CMsgDotaCombatLogEntry, CdotaUserMsgChatEvent, CdotaUserMsgChatWheel,
    CdotaUserMsgLocationPing, CdotaUserMsgSpectatorPlayerUnitOrders, DotaChatMessage,
    DotaCombatlogTypes, EDotaUserMessages,
};
use prost::Message;
use serde::Serialize;

use crate::blob::create_parsed_data_blob;
use crate::decompress::wrap_decompression;
use crate::entry::{Ability, Entry, Item};
use crate::stream::StreamingDemo;
use crate::visitors::CombatLogAnnotations;
use crate::wards::{WardClass, WardEvent, WardTracker};

const NUM_PLAYERS: usize = 10;
const DEFAULT_MAX_PINGS: usize = 10000;

// Compile-time class serializer name hashes (no preserve-metadata overhead).
const HASH_GAME_RULES: u64 = fxhash::hash_bytes(b"CDOTAGamerulesProxy");
const HASH_PLAYER_RESOURCE: u64 = fxhash::hash_bytes(b"CDOTA_PlayerResource");
const HASH_DATA_DIRE: u64 = fxhash::hash_bytes(b"CDOTA_DataDire");
const HASH_DATA_RADIANT: u64 = fxhash::hash_bytes(b"CDOTA_DataRadiant");
const HASH_WEARABLE_ITEM: u64 = fxhash::hash_bytes(b"CDOTAWearableItem");
const HASH_CDOTA_ITEM: u64 = fxhash::hash_bytes(b"CDOTA_Item");
const HASH_CDOTA_ITEM_DATA_DRIVEN: u64 = fxhash::hash_bytes(b"CDOTA_Item_DataDriven");

// Compile-time scalar field keys.
const K_PLAYER_ID_N: u64 = fkey_from_path(&["m_nPlayerID"]);
const K_PLAYER_ID_I: u64 = fkey_from_path(&["m_iPlayerID"]);
const K_PLAYER_OWNER_ID: u64 = fkey_from_path(&["m_iPlayerOwnerID"]);

const K_CELL_X: u64 = fkey_from_path(&["CBodyComponent", "m_cellX"]);
const K_CELL_Y: u64 = fkey_from_path(&["CBodyComponent", "m_cellY"]);
const K_CELL_Z: u64 = fkey_from_path(&["CBodyComponent", "m_cellZ"]);
const K_VEC_X: u64 = fkey_from_path(&["CBodyComponent", "m_vecX"]);
const K_VEC_Y: u64 = fkey_from_path(&["CBodyComponent", "m_vecY"]);
const K_VEC_Z: u64 = fkey_from_path(&["CBodyComponent", "m_vecZ"]);

const K_LIFE_STATE: u64 = fkey_from_path(&["m_lifeState"]);
const K_OWNER_ENTITY: u64 = fkey_from_path(&["m_hOwnerEntity"]);
const K_HERO_FACET_KEY: u64 = fkey_from_path(&["m_iHeroFacetKey"]);
const K_ACCOUNT_ID: u64 = fkey_from_path(&["m_iAccountID"]);
const K_ITEM_DEF_IDX: u64 = fkey_from_path(&["m_iItemDefinitionIndex"]);
const K_NEUTRAL_ACTIVE_DROP: u64 = fkey_from_path(&["m_bIsNeutralActiveDrop"]);
const K_NEUTRAL_PASSIVE_DROP: u64 = fkey_from_path(&["m_bIsNeutralPassiveDrop"]);
const K_NEUTRAL_DROP_TEAM: u64 = fkey_from_path(&["m_nNeutralDropTeam"]);

const K_ENTITY_NAME_IDX_1: u64 = fkey_from_path(&["m_pEntity", "m_nameStringTableIndex"]);
const K_ENTITY_NAME_IDX_2: u64 = fkey_from_path(&["m_pEntity", "m_nameStringableIndex"]);
const K_CURRENT_CHARGES: u64 = fkey_from_path(&["m_iCurrentCharges"]);
const K_SECONDARY_CHARGES: u64 = fkey_from_path(&["m_iSecondaryCharges"]);
const K_ABILITY_LEVEL: u64 = fkey_from_path(&["m_iLevel"]);

const K_GR_GAME_STATE: u64 = fkey_from_path(&["m_pGameRules", "m_nGameState"]);
const K_GR_GAME_TIME: u64 = fkey_from_path(&["m_pGameRules", "m_fGameTime"]);
const K_GR_GAME_PAUSED: u64 = fkey_from_path(&["m_pGameRules", "m_bGamePaused"]);
const K_GR_PAUSE_START_TICK: u64 = fkey_from_path(&["m_pGameRules", "m_nPauseStartTick"]);
const K_GR_TOTAL_PAUSED_TICKS: u64 = fkey_from_path(&["m_pGameRules", "m_nTotalPausedTicks"]);
const K_GR_GAME_START_TIME: u64 = fkey_from_path(&["m_pGameRules", "m_flGameStartTime"]);
const K_GR_PLAYERS_IN_CTRL: u64 = fkey_from_path(&["m_pGameRules", "m_iPlayerIDsInControl"]);
const K_GR_ACTIVE_TEAM: u64 = fkey_from_path(&["m_pGameRules", "m_iActiveTeam"]);

// Packet type IDs as u32 constants for O(1) match dispatch.
const PKT_NET_TICK: u32 = NetMessages::NetTick as u32;

// Lossy protobuf decoders for user-supplied chat strings: Java protobuf
// replaces invalid UTF-8 bytes with U+FFFD, whereas prost::string rejects
// the entire message when a player's display name or chat text is truncated
// mid-character.
#[derive(prost::Message)]
struct SayText2Lossy {
    #[prost(int32, optional, tag = "1")]
    entityindex: Option<i32>,
    #[prost(bytes = "vec", optional, tag = "4")]
    param1: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "5")]
    param2: Option<Vec<u8>>,
}

#[derive(prost::Message)]
struct ChatMessageLossy {
    #[prost(int32, optional, tag = "1")]
    source_player_id: Option<i32>,
    #[prost(uint32, optional, tag = "2")]
    channel_type: Option<u32>,
    #[prost(bytes = "vec", optional, tag = "3")]
    message_text: Option<Vec<u8>>,
}
const PKT_SVC_SERVER_INFO: u32 = SvcMessages::SvcServerInfo as u32;
const PKT_GE_LIST: u32 = EBaseGameEvents::GeSource1LegacyGameEventList as u32;
const PKT_GE_EVENT: u32 = EBaseGameEvents::GeSource1LegacyGameEvent as u32;
const PKT_UM_SAY_TEXT2: u32 = EBaseUserMessages::UmSayText2 as u32;
const PKT_DOTA_COMBAT_LOG: u32 = EDotaUserMessages::DotaUmCombatLogDataHltv as u32;
const PKT_DOTA_UNIT_ORDERS: u32 = EDotaUserMessages::DotaUmSpectatorPlayerUnitOrders as u32;
const PKT_DOTA_LOCATION_PING: u32 = EDotaUserMessages::DotaUmLocationPing as u32;
const PKT_DOTA_CHAT_EVENT: u32 = EDotaUserMessages::DotaUmChatEvent as u32;
const PKT_DOTA_CHAT_MESSAGE: u32 = EDotaUserMessages::DotaUmChatMessage as u32;
const PKT_DOTA_CHAT_WHEEL: u32 = EDotaUserMessages::DotaUmChatWheel as u32;

#[derive(Debug, Clone, Copy)]
pub struct ParseOptions {
    pub max_pings: usize,
    pub collect_stats: bool,
    pub blob: bool,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            max_pings: DEFAULT_MAX_PINGS,
            collect_stats: false,
            blob: false,
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct ParseStats {
    pub entries: usize,
    pub game_build: u32,
    pub final_tick: u32,
    pub game_start_time: i32,
    pub epilogue_seen: bool,
    pub duration_ms: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_counts: Option<HashMap<String, usize>>,
}

/// Holds both the dynamic-array key hash (`add_u64_to_hash(0, idx)`) and fixed-array
/// key hash (`hash_bytes("{idx:04}")`) used by `haste::entities::Entity::parse`.
#[derive(Clone, Copy)]
struct KeyPair {
    dyn_key: u64,
    fixed_key: u64,
}

fn make_key_pair_from_base(base: u64, idx: usize, suffix: Option<&str>) -> KeyPair {
    let idx_str = format!("{idx:04}");
    let dyn_idx = fxhash::add_u64_to_hash(0, idx as u64);
    let fixed_idx = fxhash::hash_bytes(idx_str.as_bytes());
    let mut dyn_key = fxhash::add_u64_to_hash(base, dyn_idx);
    let mut fixed_key = fxhash::add_u64_to_hash(base, fixed_idx);
    if let Some(s) = suffix {
        let sh = fxhash::hash_bytes(s.as_bytes());
        dyn_key = fxhash::add_u64_to_hash(dyn_key, sh);
        fixed_key = fxhash::add_u64_to_hash(fixed_key, sh);
    }
    KeyPair { dyn_key, fixed_key }
}

fn make_key_pair(prefix: &[&str], idx: usize, suffix: Option<&str>) -> KeyPair {
    make_key_pair_from_base(fkey_from_path(prefix), idx, suffix)
}

fn hash_send_node_and_var(base: Option<u64>, send_node: &str, var_name: &str) -> u64 {
    let mut acc = base;
    for part in send_node.split('.') {
        if part.is_empty() || part == "(root)" {
            continue;
        }
        let h = fxhash::hash_bytes(part.as_bytes());
        acc = Some(match acc {
            Some(a) => fxhash::add_u64_to_hash(a, h),
            None => h,
        });
    }
    let vh = fxhash::hash_bytes(var_name.as_bytes());
    match acc {
        Some(a) => fxhash::add_u64_to_hash(a, vh),
        None => vh,
    }
}

fn push_unique(vec: &mut Vec<u64>, key: u64) {
    if !vec.contains(&key) {
        vec.push(key);
    }
}

#[inline]
fn get_i32_any(entity: &Entity, keys: &[u64]) -> Option<i32> {
    for &k in keys {
        if let Some(v) = get_i32(entity, k) {
            return Some(v);
        }
    }
    None
}

#[inline]
fn get_u64_any(entity: &Entity, keys: &[u64]) -> Option<u64> {
    for &k in keys {
        if let Some(v) = get_u64(entity, k) {
            return Some(v);
        }
    }
    None
}

#[inline]
fn get_f32_any(entity: &Entity, keys: &[u64]) -> Option<f32> {
    for &k in keys {
        if let Some(v) = get_f32(entity, k) {
            return Some(v);
        }
    }
    None
}

#[inline]
fn get_i32(entity: &Entity, key: u64) -> Option<i32> {
    entity
        .get_value::<i64>(&key)
        .map(|v| v as i32)
        .or_else(|| entity.get_value::<u64>(&key).map(|v| v as i32))
}

#[inline]
fn get_i32_kp(entity: &Entity, kp: KeyPair) -> Option<i32> {
    get_i32(entity, kp.dyn_key).or_else(|| get_i32(entity, kp.fixed_key))
}

#[inline]
fn get_u32(entity: &Entity, key: u64) -> Option<u32> {
    entity
        .get_value::<u64>(&key)
        .map(|v| v as u32)
        .or_else(|| entity.get_value::<i64>(&key).map(|v| v as u32))
}

#[inline]
fn get_u32_kp(entity: &Entity, kp: KeyPair) -> Option<u32> {
    get_u32(entity, kp.dyn_key).or_else(|| get_u32(entity, kp.fixed_key))
}

#[inline]
fn get_u64(entity: &Entity, key: u64) -> Option<u64> {
    entity
        .get_value::<u64>(&key)
        .or_else(|| entity.get_value::<i64>(&key).map(|v| v as u64))
}

#[inline]
fn get_u64_kp(entity: &Entity, kp: KeyPair) -> Option<u64> {
    get_u64(entity, kp.dyn_key).or_else(|| get_u64(entity, kp.fixed_key))
}

#[inline]
fn get_f32(entity: &Entity, key: u64) -> Option<f32> {
    entity.get_value::<f32>(&key)
}

#[inline]
fn get_f32_kp(entity: &Entity, kp: KeyPair) -> Option<f32> {
    get_f32(entity, kp.dyn_key).or_else(|| get_f32(entity, kp.fixed_key))
}

#[inline]
fn get_bool(entity: &Entity, key: u64) -> Option<bool> {
    entity.get_value::<bool>(&key)
}

#[inline]
fn get_bool_kp(entity: &Entity, kp: KeyPair) -> Option<bool> {
    get_bool(entity, kp.dyn_key).or_else(|| get_bool(entity, kp.fixed_key))
}

#[inline]
fn get_entity_by_handle<'a>(ctx: &'a Context, handle: u32) -> Option<&'a Entity> {
    ctx.entities()?.get_by_ehandle(handle)
}

#[inline]
fn round_f32(v: f32) -> i32 {
    (v as f64 + 0.5).floor() as i32
}

#[inline]
fn precise_location(cell: i32, vec: f32) -> Option<f32> {
    if !vec.is_finite() {
        return None;
    }
    Some((cell as f32 * 128.0 + vec) / 128.0)
}

fn parse_game_build(game_dir: &str) -> u32 {
    if let Some(pos) = game_dir.find("dota_v") {
        let rest = &game_dir[pos + 6..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(b) = digits.parse::<u32>() {
            return b;
        }
    }
    0
}

fn combat_log_names_for_unit(unit: &str) -> [String; 2] {
    let ending = unit.strip_prefix("CDOTA_Unit_Hero_").unwrap_or(unit);
    let mut snake = String::with_capacity(14 + ending.len() + 4);
    snake.push_str("npc_dota_hero");
    for ch in ending.chars() {
        if ch.is_uppercase() {
            snake.push('_');
            for lc in ch.to_lowercase() {
                snake.push(lc);
            }
        } else {
            snake.push(ch);
        }
    }
    [
        format!("npc_dota_hero_{}", ending.to_lowercase()),
        snake,
    ]
}

struct PropKeys {
    player_team: [KeyPair; 32],
    team_slot: [KeyPair; 32],
    player_steam_id: [KeyPair; 32],
    selected_hero_id: [KeyPair; 32],
    selected_hero_handle: [KeyPair; 32],
    selected_hero_variant: [KeyPair; 32],
    has_repicked: [KeyPair; 32],
    has_randomed: [KeyPair; 32],
    has_predicted_victory: [KeyPair; 32],
    first_blood_claimed: [KeyPair; 32],
    team_fight_partic: [KeyPair; 32],
    level: [KeyPair; 32],
    kills: [KeyPair; 32],
    deaths: [KeyPair; 32],
    assists: [KeyPair; 32],
    badge_xp: [KeyPair; 32],
    deny_count: [KeyPair; 16],
    obs_placed: [KeyPair; 16],
    sen_placed: [KeyPair; 16],
    creeps_stacked: [KeyPair; 16],
    camps_stacked: [KeyPair; 16],
    rune_pickups: [KeyPair; 16],
    tower_kills: [KeyPair; 16],
    roshan_kills: [KeyPair; 16],
    net_worth: [KeyPair; 16],
    hero_damage: [KeyPair; 16],
    total_earned_gold: [KeyPair; 16],
    last_hit_count: [KeyPair; 16],
    total_earned_xp: [KeyPair; 16],
    stuns: [KeyPair; 16],
    tower_damage: [KeyPair; 16],
    hero_items: [KeyPair; 8],
    hero_items_alt: Vec<[KeyPair; 8]>,
    hero_abilities: [KeyPair; 32],
    hero_vec_abilities: [KeyPair; 32],
    banned_heroes: [KeyPair; 14],
    selected_draft_heroes: [KeyPair; 10],
    extra_time_remaining: [KeyPair; 2],
    cell_x: Vec<u64>,
    cell_y: Vec<u64>,
    cell_z: Vec<u64>,
    vec_x: Vec<u64>,
    vec_y: Vec<u64>,
    vec_z: Vec<u64>,
    account_id: Vec<u64>,
    item_def_idx: Vec<u64>,
}

impl Default for PropKeys {
    fn default() -> Self {
        let make32 = |prefix: &'static str, field: &'static str| -> [KeyPair; 32] {
            std::array::from_fn(|i| make_key_pair(&[prefix], i, Some(field)))
        };
        let make16 = |prefix: &'static str, field: &'static str| -> [KeyPair; 16] {
            std::array::from_fn(|i| make_key_pair(&[prefix], i, Some(field)))
        };
        Self {
            player_team: make32("m_vecPlayerData", "m_iPlayerTeam"),
            team_slot: make32("m_vecPlayerTeamData", "m_iTeamSlot"),
            player_steam_id: make32("m_vecPlayerData", "m_iPlayerSteamID"),
            selected_hero_id: make32("m_vecPlayerTeamData", "m_nSelectedHeroID"),
            selected_hero_handle: make32("m_vecPlayerTeamData", "m_hSelectedHero"),
            selected_hero_variant: make32("m_vecPlayerTeamData", "m_nSelectedHeroVariant"),
            has_repicked: make32("m_vecPlayerTeamData", "m_bHasRepicked"),
            has_randomed: make32("m_vecPlayerTeamData", "m_bHasRandomed"),
            has_predicted_victory: make32("m_vecPlayerTeamData", "m_bHasPredictedVictory"),
            first_blood_claimed: make32("m_vecPlayerTeamData", "m_iFirstBloodClaimed"),
            team_fight_partic: make32("m_vecPlayerTeamData", "m_flTeamFightParticipation"),
            level: make32("m_vecPlayerTeamData", "m_iLevel"),
            kills: make32("m_vecPlayerTeamData", "m_iKills"),
            deaths: make32("m_vecPlayerTeamData", "m_iDeaths"),
            assists: make32("m_vecPlayerTeamData", "m_iAssists"),
            badge_xp: make32("m_vecPlayerTeamData", "m_unSelectedHeroBadgeXP"),
            deny_count: make16("m_vecDataTeam", "m_iDenyCount"),
            obs_placed: make16("m_vecDataTeam", "m_iObserverWardsPlaced"),
            sen_placed: make16("m_vecDataTeam", "m_iSentryWardsPlaced"),
            creeps_stacked: make16("m_vecDataTeam", "m_iCreepsStacked"),
            camps_stacked: make16("m_vecDataTeam", "m_iCampsStacked"),
            rune_pickups: make16("m_vecDataTeam", "m_iRunePickups"),
            tower_kills: make16("m_vecDataTeam", "m_iTowerKills"),
            roshan_kills: make16("m_vecDataTeam", "m_iRoshanKills"),
            net_worth: make16("m_vecDataTeam", "m_iNetWorth"),
            hero_damage: make16("m_vecDataTeam", "m_flHeroDamage"),
            total_earned_gold: make16("m_vecDataTeam", "m_iTotalEarnedGold"),
            last_hit_count: make16("m_vecDataTeam", "m_iLastHitCount"),
            total_earned_xp: make16("m_vecDataTeam", "m_iTotalEarnedXP"),
            stuns: make16("m_vecDataTeam", "m_fStuns"),
            tower_damage: make16("m_vecDataTeam", "m_flTowerDamage"),
            hero_items: std::array::from_fn(|i| make_key_pair(&["m_hItems"], i, None)),
            hero_items_alt: vec![std::array::from_fn(|i| {
                make_key_pair(&["m_Inventory", "m_hItems"], i, None)
            })],
            hero_abilities: std::array::from_fn(|i| make_key_pair(&["m_hAbilities"], i, None)),
            hero_vec_abilities: std::array::from_fn(|i| {
                make_key_pair(&["m_vecAbilities"], i, None)
            }),
            banned_heroes: std::array::from_fn(|i| {
                make_key_pair(&["m_pGameRules", "m_BannedHeroes"], i, None)
            }),
            selected_draft_heroes: std::array::from_fn(|i| {
                make_key_pair(&["m_pGameRules", "m_SelectedHeroes"], i, None)
            }),
            extra_time_remaining: std::array::from_fn(|i| {
                make_key_pair(&["m_pGameRules", "m_fExtraTimeRemaining"], i, None)
            }),
            cell_x: vec![K_CELL_X],
            cell_y: vec![K_CELL_Y],
            cell_z: vec![K_CELL_Z],
            vec_x: vec![K_VEC_X],
            vec_y: vec![K_VEC_Y],
            vec_z: vec![K_VEC_Z],
            account_id: vec![K_ACCOUNT_ID],
            item_def_idx: vec![K_ITEM_DEF_IDX],
        }
    }
}

#[derive(Default)]
struct LegacyCombatLogIndices {
    event_id: i32,
    type_idx: Option<usize>,
    source_name_idx: Option<usize>,
    target_name_idx: Option<usize>,
    attacker_name_idx: Option<usize>,
    inflictor_name_idx: Option<usize>,
    attacker_illusion_idx: Option<usize>,
    target_illusion_idx: Option<usize>,
    value_idx: Option<usize>,
    health_idx: Option<usize>,
    timestamp_idx: Option<usize>,
    target_source_name_idx: Option<usize>,
    attacker_hero_idx: Option<usize>,
    target_hero_idx: Option<usize>,
    ability_level_idx: Option<usize>,
    gold_reason_idx: Option<usize>,
    xp_reason_idx: Option<usize>,
}

fn ge_key_i32(
    keys: &[haste::valveprotos::common::c_msg_source1_legacy_game_event::KeyT],
    idx: Option<usize>,
) -> Option<i32> {
    let k = keys.get(idx?)?;
    k.val_long
        .or(k.val_short)
        .or(k.val_byte)
        .or_else(|| k.val_uint64.map(|v| v as i32))
}

fn ge_key_u32(
    keys: &[haste::valveprotos::common::c_msg_source1_legacy_game_event::KeyT],
    idx: Option<usize>,
) -> Option<u32> {
    ge_key_i32(keys, idx).map(|v| v as u32)
}

fn ge_key_f32(
    keys: &[haste::valveprotos::common::c_msg_source1_legacy_game_event::KeyT],
    idx: Option<usize>,
) -> Option<f32> {
    keys.get(idx?)?.val_float
}

fn ge_key_bool(
    keys: &[haste::valveprotos::common::c_msg_source1_legacy_game_event::KeyT],
    idx: Option<usize>,
) -> Option<bool> {
    keys.get(idx?)?.val_bool
}

struct OpenDotaVisitor {
    props: PropKeys,
    opts: ParseOptions,
    ndjson_out: Option<BufWriter<Vec<u8>>>,
    final_entries: Vec<Entry>,
    log_buffer: Option<VecDeque<Entry>>,
    combat_log: CombatLogAnnotations,
    wards: WardTracker,
    pending_combat_log: Vec<CMsgDotaCombatLogEntry>,
    legacy_cl: Option<LegacyCombatLogIndices>,
    send_tables_resolved: bool,

    // Map from fxhash(network_name) -> network_name populated once from CDemoClassInfo.
    class_names: HashMap<u64, Box<str>>,
    // Pre-classified hashes for CDOTA_Item_* classes (item_suffix, is_tier_token) for O(1) entity checks.
    item_classes: HashMap<u64, (Box<str>, bool)>,

    last_tick: i32,
    net_tick: u32,
    game_time: i32,
    game_start_time: i32,
    next_interval: i32,
    has_interval: bool,
    init_done: bool,
    post_game: bool,
    epilogue: bool,

    valid_indices: [usize; NUM_PLAYERS],
    name_to_slot: HashMap<String, i32>,
    abilities_tracking: HashMap<String, HashMap<String, i32>>,
    abilities_track_empty: bool,
    combat_log_names_by_unit: HashMap<String, [String; 2]>,
    steam_id_to_player_slot: HashMap<u64, i32>,
    cosmetics_map: HashMap<i32, i32>,
    dota_plus_xp_map: HashMap<i32, i32>,
    starting_items_written: [bool; NUM_PLAYERS],

    ping_count: usize,
    draft_order_processed: [bool; 24],
    draft_order: i32,
    draft_start_time_processed: bool,
    dota_plus_processed: bool,

    was_paused: bool,
    pause_start_tick: i32,
    pause_start_game_time: i32,

    pr_dirty: bool,
    last_assists: [Option<i32>; NUM_PLAYERS],
    last_deaths: [Option<i32>; NUM_PLAYERS],
    last_kills: [Option<i32>; NUM_PLAYERS],

    game_rules_idx: Option<i32>,
    player_resource_idx: Option<i32>,
    data_dire_idx: Option<i32>,
    data_radiant_idx: Option<i32>,

    entry_count: usize,
    type_counts: Option<HashMap<String, usize>>,
    final_tick: u32,
    game_build: u32,
}

impl OpenDotaVisitor {
    fn new(opts: ParseOptions) -> Self {
        Self {
            props: PropKeys::default(),
            opts,
            ndjson_out: if opts.blob {
                None
            } else {
                Some(BufWriter::with_capacity(
                    256 * 1024,
                    Vec::with_capacity(4 * 1024 * 1024),
                ))
            },
            final_entries: if opts.blob {
                Vec::with_capacity(131072)
            } else {
                Vec::new()
            },
            log_buffer: Some(VecDeque::with_capacity(2048)),
            combat_log: CombatLogAnnotations::default(),
            wards: WardTracker::default(),
            pending_combat_log: Vec::with_capacity(64),
            legacy_cl: None,
            send_tables_resolved: false,
            class_names: HashMap::with_capacity(1024),
            item_classes: HashMap::with_capacity(256),
            last_tick: -2,
            net_tick: 0,
            game_time: 0,
            game_start_time: 0,
            next_interval: 0,
            has_interval: false,
            init_done: false,
            post_game: false,
            epilogue: false,
            valid_indices: [0; NUM_PLAYERS],
            name_to_slot: HashMap::with_capacity(24),
            abilities_tracking: HashMap::with_capacity(16),
            abilities_track_empty: true,
            combat_log_names_by_unit: HashMap::with_capacity(16),
            steam_id_to_player_slot: HashMap::with_capacity(16),
            cosmetics_map: HashMap::with_capacity(128),
            dota_plus_xp_map: HashMap::with_capacity(16),
            starting_items_written: [false; NUM_PLAYERS],
            ping_count: 0,
            draft_order_processed: [false; 24],
            draft_order: 1,
            draft_start_time_processed: false,
            dota_plus_processed: false,
            was_paused: false,
            pause_start_tick: 0,
            pause_start_game_time: 0,
            pr_dirty: false,
            last_assists: [None; NUM_PLAYERS],
            last_deaths: [None; NUM_PLAYERS],
            last_kills: [None; NUM_PLAYERS],
            game_rules_idx: None,
            player_resource_idx: None,
            data_dire_idx: None,
            data_radiant_idx: None,
            entry_count: 0,
            type_counts: if opts.collect_stats {
                Some(HashMap::with_capacity(48))
            } else {
                None
            },
            final_tick: 0,
            game_build: 0,
        }
    }

    fn emit(&mut self, mut entry: Entry) -> Result<()> {
        if !self.epilogue && self.game_start_time == 0 {
            if let Some(buf) = self.log_buffer.as_mut() {
                buf.push_back(entry);
                return Ok(());
            }
        }
        entry.time -= self.game_start_time;
        self.entry_count += 1;
        if let Some(counts) = self.type_counts.as_mut() {
            let t = entry.r#type.as_deref().unwrap_or("");
            if let Some(c) = counts.get_mut(t) {
                *c += 1;
            } else {
                counts.insert(t.to_string(), 1);
            }
        }
        if self.opts.blob {
            self.final_entries.push(entry);
        } else if let Some(out) = self.ndjson_out.as_mut() {
            serde_json::to_writer(&mut *out, &entry)?;
            out.write_all(b"\n")?;
        }
        Ok(())
    }

    fn flush_log_buffer(&mut self) -> Result<()> {
        if let Some(mut buf) = self.log_buffer.take() {
            while let Some(e) = buf.pop_front() {
                self.emit(e)?;
            }
        }
        Ok(())
    }

    #[inline]
    fn get_player_slot(&self, entity: &Entity) -> Option<i32> {
        let slot = get_i32(entity, K_PLAYER_ID_N)
            .or_else(|| get_i32(entity, K_PLAYER_ID_I))
            .or_else(|| get_i32(entity, K_PLAYER_OWNER_ID))?;
        Some(slot / 2)
    }

    #[inline]
    fn lookup_string_table<'a>(ctx: &'a Context, table: &str, idx: i32) -> Option<&'a str> {
        let st = ctx.string_tables()?.find_table(table)?;
        let item = st.get_item(idx)?;
        let bytes = item.string.as_deref()?;
        std::str::from_utf8(bytes).ok()
    }

    fn assist_slots(&self, raw: &[i32]) -> Option<Vec<i32>> {
        if raw.is_empty() {
            return None;
        }
        let mut slots = Vec::with_capacity(raw.len());
        for &pid in raw {
            for (i, &vi) in self.valid_indices.iter().enumerate() {
                if vi == pid as usize {
                    slots.push(i as i32);
                }
            }
        }
        if slots.is_empty() {
            None
        } else {
            Some(slots)
        }
    }

    fn resolve_send_tables(&mut self, data: &[u8]) {
        if self.send_tables_resolved {
            return;
        }
        let Ok(st) = CDemoSendTables::decode(data) else {
            return;
        };
        let raw = st.data.unwrap_or_default();
        // Skip leading varint32/64 byte length prefix before CsvcMsgFlattenedSerializer.
        let mut idx = 0usize;
        while idx < raw.len() {
            let b = raw[idx];
            idx += 1;
            if (b & 0x80) == 0 {
                break;
            }
        }
        let Ok(fs) = CsvcMsgFlattenedSerializer::decode(&raw[idx..]) else {
            return;
        };
        let body_comp_hash = fxhash::hash_bytes(b"CBodyComponent");
        let mut seen_h_items_bases: Vec<u64> = Vec::new();
        for field in &fs.fields {
            let Some(vn_sym) = field.var_name_sym else {
                continue;
            };
            let Some(var_name) = fs.symbols.get(vn_sym as usize) else {
                continue;
            };
            let send_node = field
                .send_node_sym
                .and_then(|s| fs.symbols.get(s as usize))
                .map(|s| s.as_str())
                .unwrap_or("");

            match var_name.as_str() {
                "m_cellX" => push_unique(
                    &mut self.props.cell_x,
                    hash_send_node_and_var(Some(body_comp_hash), send_node, "m_cellX"),
                ),
                "m_cellY" => push_unique(
                    &mut self.props.cell_y,
                    hash_send_node_and_var(Some(body_comp_hash), send_node, "m_cellY"),
                ),
                "m_cellZ" => push_unique(
                    &mut self.props.cell_z,
                    hash_send_node_and_var(Some(body_comp_hash), send_node, "m_cellZ"),
                ),
                "m_vecX" => push_unique(
                    &mut self.props.vec_x,
                    hash_send_node_and_var(Some(body_comp_hash), send_node, "m_vecX"),
                ),
                "m_vecY" => push_unique(
                    &mut self.props.vec_y,
                    hash_send_node_and_var(Some(body_comp_hash), send_node, "m_vecY"),
                ),
                "m_vecZ" => push_unique(
                    &mut self.props.vec_z,
                    hash_send_node_and_var(Some(body_comp_hash), send_node, "m_vecZ"),
                ),
                "m_iAccountID" => push_unique(
                    &mut self.props.account_id,
                    hash_send_node_and_var(None, send_node, "m_iAccountID"),
                ),
                "m_iItemDefinitionIndex" => push_unique(
                    &mut self.props.item_def_idx,
                    hash_send_node_and_var(None, send_node, "m_iItemDefinitionIndex"),
                ),
                "m_hItems" => {
                    let base = hash_send_node_and_var(None, send_node, "m_hItems");
                    if !seen_h_items_bases.contains(&base) {
                        seen_h_items_bases.push(base);
                        let arr = std::array::from_fn(|i| make_key_pair_from_base(base, i, None));
                        if seen_h_items_bases.len() == 1 {
                            self.props.hero_items = arr;
                        } else {
                            self.props.hero_items_alt.push(arr);
                        }
                    }
                }
                _ => {}
            }
        }
        self.send_tables_resolved = true;
    }

    fn flush_combat_log(&mut self, ctx: &Context) -> Result<()> {
        if !self.pending_combat_log.is_empty() {
            let queued = std::mem::take(&mut self.pending_combat_log);
            for cle in queued {
                self.handle_combat_log(ctx, cle)?;
            }
        }
        Ok(())
    }

    fn flush_tick_end(&mut self, ctx: &Context) -> Result<()> {
        self.flush_combat_log(ctx)?;
        self.flush_wards(ctx)
    }

    fn emit_ward(
        &mut self,
        ctx: &Context,
        ward: &Entity,
        ward_class: WardClass,
        event: WardEvent,
    ) -> Result<()> {
        let mut entry = Entry::new(self.game_time);
        entry.ehandle = Some(ward.ehandle() as i32);

        if let (Some(cx), Some(cy), Some(cz), Some(vx), Some(vy), Some(vz)) = (
            get_i32_any(ward, &self.props.cell_x),
            get_i32_any(ward, &self.props.cell_y),
            get_i32_any(ward, &self.props.cell_z),
            get_f32_any(ward, &self.props.vec_x),
            get_f32_any(ward, &self.props.vec_y),
            get_f32_any(ward, &self.props.vec_z),
        ) {
            entry.x = precise_location(cx, vx);
            entry.y = precise_location(cy, vy);
            entry.z = precise_location(cz, vz);
        }

        let life_state = get_i32(ward, K_LIFE_STATE).unwrap_or(0);
        let entity_left = life_state == 1;
        entry.entityleft = Some(entity_left);

        let mut kind = match ward_class {
            WardClass::Observer => "obs".to_string(),
            WardClass::Sentry => "sen".to_string(),
        };
        if entity_left {
            kind.push_str("_left");
        }
        entry.r#type = Some(kind);

        if let Some(owner_handle) = get_u32(ward, K_OWNER_ENTITY) {
            if let Some(owner) = get_entity_by_handle(ctx, owner_handle) {
                entry.slot = self.get_player_slot(owner);
            }
        }

        if let WardEvent::Killed(killer) = event {
            entry.attackername = Some(killer.into());
        }
        self.emit(entry)
    }

    fn flush_wards(&mut self, ctx: &Context) -> Result<()> {
        let events = self.wards.drain_tick_end();
        if events.is_empty() {
            return Ok(());
        }
        let Some(entities) = ctx.entities() else {
            return Ok(());
        };
        for (entity_idx, ward_class, event) in events {
            let Some(ward) = entities.get(&entity_idx) else {
                continue;
            };
            self.emit_ward(ctx, ward, ward_class, event)?;
        }
        Ok(())
    }

    fn track_assist_counters(&mut self, pr: &Entity, tick: i32) -> Result<()> {
        let game_time = self.game_time;
        for i in 0..NUM_PLAYERS {
            let vi = self.valid_indices[i];
            if let Some(v) = get_i32_kp(pr, self.props.assists[vi]) {
                let prev = self.last_assists[i];
                self.last_assists[i] = Some(v);
                if let Some(p) = prev {
                    if v > p {
                        let mut e = Entry::new(game_time);
                        e.r#type = Some("assist_tick".into());
                        e.slot = Some(i as i32);
                        e.value = Some(v - p);
                        e.tick = Some(tick);
                        self.emit(e)?;
                    }
                }
            }
            if let Some(v) = get_i32_kp(pr, self.props.deaths[vi]) {
                let prev = self.last_deaths[i];
                self.last_deaths[i] = Some(v);
                if let Some(p) = prev {
                    if v > p {
                        let mut e = Entry::new(game_time);
                        e.r#type = Some("death_tick".into());
                        e.slot = Some(i as i32);
                        e.value = Some(v - p);
                        e.tick = Some(tick);
                        self.emit(e)?;
                    }
                }
            }
            if let Some(v) = get_i32_kp(pr, self.props.kills[vi]) {
                let prev = self.last_kills[i];
                self.last_kills[i] = Some(v);
                if let Some(p) = prev {
                    if v > p {
                        let mut e = Entry::new(game_time);
                        e.r#type = Some("kill_tick".into());
                        e.slot = Some(i as i32);
                        e.value = Some(v - p);
                        e.tick = Some(tick);
                        self.emit(e)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn get_hero_inventory(&self, ctx: &Context, hero: &Entity) -> Vec<Item> {
        let Some(entity_names) = ctx
            .string_tables()
            .and_then(|st| st.find_table("EntityNames"))
        else {
            return Vec::new();
        };
        let mut inv = Vec::with_capacity(8);
        for i in 0..8 {
            let mut item_handle = get_u32_kp(hero, self.props.hero_items[i]);
            if item_handle.is_none() {
                for alt in &self.props.hero_items_alt {
                    if let Some(h) = get_u32_kp(hero, alt[i]) {
                        item_handle = Some(h);
                        break;
                    }
                }
            }
            let Some(item_handle) = item_handle else {
                continue;
            };
            let Some(item_ent) = get_entity_by_handle(ctx, item_handle) else {
                continue;
            };
            let Some(name_idx) = get_i32(item_ent, K_ENTITY_NAME_IDX_1)
                .or_else(|| get_i32(item_ent, K_ENTITY_NAME_IDX_2))
            else {
                continue;
            };
            let Some(item_name) = entity_names
                .get_item(name_idx)
                .and_then(|row| row.string.as_deref())
                .and_then(|b| std::str::from_utf8(b).ok())
            else {
                continue;
            };
            if item_name.is_empty() {
                continue;
            }
            let charges = get_i32(item_ent, K_CURRENT_CHARGES).filter(|&c| c != 0);
            let sec_charges = get_i32(item_ent, K_SECONDARY_CHARGES).filter(|&c| c != 0);
            inv.push(Item {
                id: item_name.into(),
                slot: i as i32,
                num_charges: charges,
                num_secondary_charges: sec_charges,
            });
        }
        // Fallback for haste's FixedArray key hashing on `m_hItems`: reconstruct slots 0..8
        // from `CDOTA_Item_*` entities currently owned by this hero (excluding slot-15 TP scroll).
        if inv.is_empty() {
            if let Some(entities) = ctx.entities() {
                let hero_idx = hero.index();
                let mut owned: Vec<(i32, &Entity)> = Vec::new();
                for (&ent_idx, ent) in entities.iter() {
                    let h = ent.serializer().serializer_name.hash;
                    if h != HASH_CDOTA_ITEM
                        && h != HASH_CDOTA_ITEM_DATA_DRIVEN
                        && !self.item_classes.contains_key(&h)
                    {
                        continue;
                    }
                    let Some(owner_h) = get_u32(ent, K_OWNER_ENTITY) else {
                        continue;
                    };
                    if !is_ehandle_valid(owner_h) || ehandle_to_index(owner_h) != hero_idx {
                        continue;
                    }
                    owned.push((ent_idx, ent));
                }
                owned.sort_unstable_by_key(|(idx, _)| *idx);
                let mut slot_idx = 0i32;
                for (_, item_ent) in owned {
                    if slot_idx >= 8 {
                        break;
                    }
                    let Some(name_idx) = get_i32(item_ent, K_ENTITY_NAME_IDX_1)
                        .or_else(|| get_i32(item_ent, K_ENTITY_NAME_IDX_2))
                    else {
                        continue;
                    };
                    let Some(item_name) = entity_names
                        .get_item(name_idx)
                        .and_then(|row| row.string.as_deref())
                        .and_then(|b| std::str::from_utf8(b).ok())
                    else {
                        continue;
                    };
                    if item_name.is_empty() || item_name == "item_tpscroll" {
                        continue;
                    }
                    let charges = get_i32(item_ent, K_CURRENT_CHARGES).filter(|&c| c != 0);
                    let sec_charges = get_i32(item_ent, K_SECONDARY_CHARGES).filter(|&c| c != 0);
                    inv.push(Item {
                        id: item_name.into(),
                        slot: slot_idx,
                        num_charges: charges,
                        num_secondary_charges: sec_charges,
                    });
                    slot_idx += 1;
                }
            }
        }
        inv
    }

    fn get_hero_abilities(&self, ctx: &Context, hero: &Entity) -> Vec<Ability> {
        let Some(entity_names) = ctx
            .string_tables()
            .and_then(|st| st.find_table("EntityNames"))
        else {
            return Vec::new();
        };
        let mut list = Vec::with_capacity(16);
        for i in 0..32 {
            let Some(ab_handle) = get_u32_kp(hero, self.props.hero_abilities[i])
                .or_else(|| get_u32_kp(hero, self.props.hero_vec_abilities[i]))
            else {
                continue;
            };
            let Some(ab_ent) = get_entity_by_handle(ctx, ab_handle) else {
                continue;
            };
            let Some(name_idx) = get_i32(ab_ent, K_ENTITY_NAME_IDX_1)
                .or_else(|| get_i32(ab_ent, K_ENTITY_NAME_IDX_2))
            else {
                continue;
            };
            let Some(ab_name) = entity_names
                .get_item(name_idx)
                .and_then(|row| row.string.as_deref())
                .and_then(|b| std::str::from_utf8(b).ok())
            else {
                continue;
            };
            if ab_name.is_empty() {
                continue;
            }
            let Some(lvl) = get_i32(ab_ent, K_ABILITY_LEVEL) else {
                continue;
            };
            list.push(Ability {
                id: ab_name.into(),
                level: lvl,
            });
        }
        list
    }

    fn on_tick_start(&mut self, ctx: &Context, tick: i32) -> Result<()> {
        let Some(entities) = ctx.entities() else {
            return Ok(());
        };
        let grp = self.game_rules_idx.and_then(|i| entities.get(&i));
        let pr = self.player_resource_idx.and_then(|i| entities.get(&i));
        let d_data = self.data_dire_idx.and_then(|i| entities.get(&i));
        let r_data = self.data_radiant_idx.and_then(|i| entities.get(&i));

        if let Some(pr_ent) = pr {
            if self.init_done && self.pr_dirty {
                self.track_assist_counters(pr_ent, tick)?;
                self.pr_dirty = false;
            }
        }

        let mut draft_stage: Option<i32> = None;
        if let Some(grp_ent) = grp {
            draft_stage = get_i32(grp_ent, K_GR_GAME_STATE);

            if let Some(old_time) = get_f32(grp_ent, K_GR_GAME_TIME) {
                if old_time != 0.0 {
                    self.game_time = round_f32(old_time);
                }
            } else if let Some(is_paused) = get_bool(grp_ent, K_GR_GAME_PAUSED) {
                let time_tick = if is_paused {
                    get_i32(grp_ent, K_GR_PAUSE_START_TICK).unwrap_or(self.net_tick as i32)
                } else {
                    self.net_tick as i32
                };
                let paused_ticks = get_i32(grp_ent, K_GR_TOTAL_PAUSED_TICKS).unwrap_or(0);
                self.game_time = round_f32((time_tick - paused_ticks) as f32 / 30.0);

                if is_paused && !self.was_paused {
                    self.pause_start_tick = time_tick;
                    self.pause_start_game_time = self.game_time;
                    self.was_paused = true;
                } else if !is_paused && self.was_paused {
                    let dur = round_f32((time_tick - self.pause_start_tick) as f32 / 30.0);
                    if dur > 0 {
                        let mut pe = Entry::new(self.pause_start_game_time);
                        pe.r#type = Some("game_paused".into());
                        pe.key = Some("pause_duration".into());
                        pe.value = Some(dur);
                        self.emit(pe)?;
                    }
                    self.was_paused = false;
                }
            }

            if let Some(gs) = get_f32(grp_ent, K_GR_GAME_START_TIME) {
                let curr_gs = round_f32(gs);
                if self.game_start_time == 0 && curr_gs != 0 {
                    self.game_start_time = curr_gs;
                    self.flush_log_buffer()?;
                }
            }

            if draft_stage == Some(2) {
                if !self.draft_start_time_processed {
                    if let Some(in_ctrl) = get_u64(grp_ent, K_GR_PLAYERS_IN_CTRL) {
                        if in_ctrl != 0 {
                            let mut e = Entry::new(self.game_time);
                            e.r#type = Some("draft_start".into());
                            self.emit(e)?;
                            self.draft_start_time_processed = true;
                        }
                    }
                }

                let mut draft_heroes = [0i32; 24];
                for i in 0..14 {
                    draft_heroes[i] =
                        get_i32_kp(grp_ent, self.props.banned_heroes[i]).unwrap_or(0);
                }
                for i in 0..10 {
                    draft_heroes[14 + i] =
                        get_i32_kp(grp_ent, self.props.selected_draft_heroes[i]).unwrap_or(0);
                }
                for i in 0..24 {
                    if draft_heroes[i] > 0 && !self.draft_order_processed[i] {
                        self.draft_order_processed[i] = true;
                        let mut entry = Entry::new(self.game_time);
                        entry.r#type = Some("draft_timings".into());
                        entry.draft_order = Some(self.draft_order);
                        self.draft_order += 1;
                        entry.pick = Some(i >= 14);
                        entry.hero_id = Some(draft_heroes[i]);
                        entry.draft_active_team = get_i32(grp_ent, K_GR_ACTIVE_TEAM);
                        if let Some(ex0) = get_f32_kp(grp_ent, self.props.extra_time_remaining[0]) {
                            entry.draft_extime0 = Some(round_f32(ex0));
                        }
                        if let Some(ex1) = get_f32_kp(grp_ent, self.props.extra_time_remaining[1]) {
                            entry.draft_extime1 = Some(round_f32(ex1));
                        }
                        self.emit(entry)?;
                    }
                }
            }

            if !self.has_interval && self.game_time != 0 {
                self.next_interval = self.game_time;
                self.has_interval = true;
            }
        }

        let Some(pr_ent) = pr else {
            return Ok(());
        };

        if !self.init_done {
            let mut added = 0usize;
            let mut has_waiting = false;
            let mut player_entries = Vec::with_capacity(NUM_PLAYERS);
            for i in 0..30 {
                if added >= NUM_PLAYERS {
                    break;
                }
                let Some(player_team) = get_i32_kp(pr_ent, self.props.player_team[i]) else {
                    continue;
                };
                let Some(team_slot) = get_i32_kp(pr_ent, self.props.team_slot[i]) else {
                    continue;
                };
                let Some(steam_id) = get_u64_kp(pr_ent, self.props.player_steam_id[i]) else {
                    continue;
                };
                if player_team == 2 || player_team == 3 {
                    let pslot = if player_team == 3 {
                        team_slot + 128
                    } else {
                        team_slot
                    };
                    let mut pe = Entry::new(self.game_time);
                    pe.r#type = Some("player_slot".into());
                    pe.key = Some(added.to_string());
                    pe.value = Some(pslot);
                    player_entries.push(pe);
                    self.valid_indices[added] = i;
                    added += 1;
                    self.steam_id_to_player_slot.insert(steam_id, pslot);
                } else if player_team == 14 {
                    has_waiting = true;
                    break;
                }
            }
            if !has_waiting && added > 0 {
                for pe in player_entries {
                    self.emit(pe)?;
                }
                self.init_done = true;
            }
        }

        if self.init_done && !self.post_game && self.game_time >= self.next_interval {
            for i in 0..NUM_PLAYERS {
                let vi = self.valid_indices[i];
                let hero = get_i32_kp(pr_ent, self.props.selected_hero_id[vi]).unwrap_or(0);
                let handle = get_u32_kp(pr_ent, self.props.selected_hero_handle[vi]).unwrap_or(0);
                let player_team = get_i32_kp(pr_ent, self.props.player_team[vi]).unwrap_or(0);
                let team_slot = get_i32_kp(pr_ent, self.props.team_slot[vi]).unwrap_or(-1);

                let mut variant = get_i32_kp(pr_ent, self.props.selected_hero_variant[vi]);
                let mut facet_hero_id: Option<i32> = None;

                let data_team = if player_team == 2 { r_data } else { d_data };

                let mut entry = Entry::new(self.game_time);
                entry.r#type = Some("interval".into());
                entry.slot = Some(i as i32);
                entry.stage = draft_stage;

                entry.repicked = get_bool_kp(pr_ent, self.props.has_repicked[vi]);
                entry.randomed = get_bool_kp(pr_ent, self.props.has_randomed[vi]);
                entry.pred_vict = get_bool_kp(pr_ent, self.props.has_predicted_victory[vi]);
                entry.firstblood_claimed =
                    get_i32_kp(pr_ent, self.props.first_blood_claimed[vi]);
                if let Some(tfp) = get_f32_kp(pr_ent, self.props.team_fight_partic[vi]) {
                    if tfp.is_finite() {
                        entry.teamfight_participation = Some(tfp);
                    }
                }
                entry.level = get_i32_kp(pr_ent, self.props.level[vi]);
                entry.kills = get_i32_kp(pr_ent, self.props.kills[vi]);
                entry.deaths = get_i32_kp(pr_ent, self.props.deaths[vi]);
                entry.assists = get_i32_kp(pr_ent, self.props.assists[vi]);

                if let Some(dt) = data_team {
                    if (0..16).contains(&team_slot) {
                        let ts = team_slot as usize;
                        entry.denies = get_i32_kp(dt, self.props.deny_count[ts]);
                        if let Some(obs) = get_i32_kp(dt, self.props.obs_placed[ts]) {
                            entry.obs_placed = Some(obs);
                            entry.observers_placed = Some(obs);
                        }
                        entry.sen_placed = get_i32_kp(dt, self.props.sen_placed[ts]);
                        entry.creeps_stacked = get_i32_kp(dt, self.props.creeps_stacked[ts]);
                        entry.camps_stacked = get_i32_kp(dt, self.props.camps_stacked[ts]);
                        entry.rune_pickups = get_i32_kp(dt, self.props.rune_pickups[ts]);
                        entry.towers_killed = get_i32_kp(dt, self.props.tower_kills[ts]);
                        entry.roshans_killed = get_i32_kp(dt, self.props.roshan_kills[ts]);
                        entry.networth = get_i32_kp(dt, self.props.net_worth[ts]);
                        if let Some(hd) = get_f32_kp(dt, self.props.hero_damage[ts]) {
                            entry.hero_damage = Some(round_f32(hd));
                        }
                        entry.gold = get_i32_kp(dt, self.props.total_earned_gold[ts]);
                        entry.lh = get_i32_kp(dt, self.props.last_hit_count[ts]);
                        entry.xp = get_i32_kp(dt, self.props.total_earned_xp[ts]);
                        if let Some(st) = get_f32_kp(dt, self.props.stuns[ts]) {
                            if st.is_finite() {
                                entry.stuns = Some(st);
                            }
                        }
                        if let Some(td) = get_f32_kp(dt, self.props.tower_damage[ts]) {
                            entry.tower_damage = Some(round_f32(td));
                        }
                    }
                }

                if let Some(hero_ent) = get_entity_by_handle(ctx, handle) {
                    if let (Some(cx), Some(cy), Some(vx), Some(vy)) = (
                        get_i32_any(hero_ent, &self.props.cell_x),
                        get_i32_any(hero_ent, &self.props.cell_y),
                        get_f32_any(hero_ent, &self.props.vec_x),
                        get_f32_any(hero_ent, &self.props.vec_y),
                    ) {
                        entry.x = precise_location(cx, vx);
                        entry.y = precise_location(cy, vy);
                    }

                    if let Some(fk) = get_u64(hero_ent, K_HERO_FACET_KEY) {
                        facet_hero_id = Some((fk >> 32) as i32);
                        variant = Some((fk & 0xFF) as i32);
                    }

                    let hero_hash = hero_ent.serializer().serializer_name.hash;
                    let unit_name = self
                        .class_names
                        .get(&hero_hash)
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    entry.unit = Some(unit_name.clone());
                    entry.hero_id = Some(hero);
                    entry.variant = variant;
                    entry.facet_hero_id = facet_hero_id;
                    entry.life_state = get_i32(hero_ent, K_LIFE_STATE);

                    if hero > 0 && unit_name.starts_with("CDOTA_Unit_Hero_") {
                        let cl_names = self
                            .combat_log_names_by_unit
                            .entry(unit_name.clone())
                            .or_insert_with(|| combat_log_names_for_unit(&unit_name))
                            .clone();
                        let cl_name = cl_names[0].clone();
                        self.name_to_slot.insert(cl_names[0].clone(), i as i32);
                        self.name_to_slot.insert(cl_names[1].clone(), i as i32);

                        let abilities = self.get_hero_abilities(ctx, hero_ent);
                        for ab in abilities {
                            let prev_lvl = self
                                .abilities_tracking
                                .get(&cl_name)
                                .and_then(|m| m.get(&ab.id))
                                .copied();
                            if prev_lvl != Some(ab.level) || self.abilities_track_empty {
                                let mut ae = Entry::new(self.game_time);
                                ae.r#type = Some("DOTA_ABILITY_LEVEL".into());
                                ae.targetname = Some(cl_name.clone());
                                ae.valuename = Some(ab.id.clone());
                                ae.abilitylevel = Some(ab.level);
                                self.emit(ae)?;
                                self.abilities_tracking
                                    .entry(cl_name.clone())
                                    .or_default()
                                    .insert(ab.id, ab.level);
                                self.abilities_track_empty = false;
                            }
                        }

                        let need_starting = self.game_time - self.game_start_time - 1 == 0;
                        let need_initial_purchase = !self.starting_items_written[i];
                        if !self.opts.blob || need_starting || need_initial_purchase {
                            let inv = self.get_hero_inventory(ctx, hero_ent);
                            let player_val = if i < 5 { i as i32 } else { (123 + i) as i32 };

                            if need_starting {
                                for item in &inv {
                                    let mut se = Entry::new(self.game_time);
                                    se.r#type = Some("STARTING_ITEM".into());
                                    se.targetname = Some(cl_name.clone());
                                    se.valuename = Some(item.id.clone());
                                    se.slot = Some(i as i32);
                                    se.value = Some(player_val);
                                    se.itemslot = Some(item.slot);
                                    se.charges = item.num_charges;
                                    se.secondary_charges = item.num_secondary_charges;
                                    self.emit(se)?;
                                }
                            }

                            if need_initial_purchase {
                                self.starting_items_written[i] = true;
                                for item in &inv {
                                    let mut pe = Entry::new(self.game_time);
                                    pe.r#type = Some("DOTA_COMBATLOG_PURCHASE".into());
                                    pe.slot = Some(i as i32);
                                    pe.value = Some(player_val);
                                    pe.valuename = Some(item.id.clone());
                                    pe.targetname = Some(cl_name.clone());
                                    pe.charges = item.num_charges;
                                    self.emit(pe)?;
                                }
                            }
                            if !self.opts.blob {
                                entry.hero_inventory = Some(inv);
                            }
                        }
                    }
                }

                self.emit(entry)?;
            }
            self.next_interval += 1;
        }

        if self.post_game && !self.dota_plus_processed {
            for i in 0..NUM_PLAYERS {
                let xp = get_i32_kp(pr_ent, self.props.badge_xp[i]).unwrap_or(0);
                if let Some(steam_id) = get_u64_kp(pr_ent, self.props.player_steam_id[i]) {
                    if let Some(&pslot) = self.steam_id_to_player_slot.get(&steam_id) {
                        self.dota_plus_xp_map.insert(pslot, xp);
                    }
                }
            }
            self.dota_plus_processed = true;
        }

        Ok(())
    }

    fn handle_combat_log(&mut self, ctx: &Context, cle: CMsgDotaCombatLogEntry) -> Result<()> {
        let Some(ts) = cle.timestamp else {
            return Ok(());
        };
        let time = round_f32(ts);
        self.game_time = time;

        let cl_ord = cle.r#type.unwrap_or(-1);
        let Ok(cl_type) = DotaCombatlogTypes::try_from(cl_ord) else {
            return Ok(());
        };

        let attacker_name = cle
            .attacker_name
            .and_then(|idx| Self::lookup_string_table(ctx, "CombatLogNames", idx as i32))
            .unwrap_or("dota_unknown");
        let target_name = cle
            .target_name
            .and_then(|idx| Self::lookup_string_table(ctx, "CombatLogNames", idx as i32))
            .unwrap_or("dota_unknown");
        let damage_source_name = cle
            .damage_source_name
            .and_then(|idx| Self::lookup_string_table(ctx, "CombatLogNames", idx as i32))
            .unwrap_or("dota_unknown");
        let target_source_name = cle
            .target_source_name
            .and_then(|idx| Self::lookup_string_table(ctx, "CombatLogNames", idx as i32))
            .unwrap_or("dota_unknown");
        let inflictor_name = cle
            .inflictor_name
            .and_then(|idx| Self::lookup_string_table(ctx, "CombatLogNames", idx as i32))
            .unwrap_or("dota_unknown");

        // Feed ward killer tracker (matches source2-demo: damage_source_name only when present).
        if let Some(dmg_src) = cle
            .damage_source_name
            .filter(|&idx| idx > 0)
            .and_then(|idx| Self::lookup_string_table(ctx, "CombatLogNames", idx as i32))
        {
            self.wards
                .on_combat_log_death(cl_type, target_name, dmg_src);
        }

        let mut entry = Entry::new(time);
        entry.r#type = Some(cl_type.as_str_name().into());
        entry.attackername = Some(attacker_name.into());
        entry.targetname = Some(target_name.into());
        entry.sourcename = Some(damage_source_name.into());
        entry.targetsourcename = Some(target_source_name.into());
        entry.inflictor = Some(inflictor_name.into());
        entry.attackerhero = Some(cle.is_attacker_hero.unwrap_or(false));
        entry.targethero = Some(cle.is_target_hero.unwrap_or(false));
        entry.attackerillusion = Some(cle.is_attacker_illusion.unwrap_or(false));
        entry.targetillusion = Some(cle.is_target_illusion.unwrap_or(false));
        entry.value = Some(cle.value.unwrap_or_default() as i32);

        if cl_type == DotaCombatlogTypes::DotaCombatlogDeath && cle.is_target_hero.unwrap_or(false)
        {
            entry.tick = Some(ctx.tick());
            entry.assist_slots = self.assist_slots(&cle.assist_players);
        }

        if let Some(stun) = cle.stun_duration {
            if stun.is_finite() && stun > 0.0 {
                entry.stun_duration = Some(stun);
            }
        }
        if let Some(slow) = cle.slow_duration {
            if slow.is_finite() && slow > 0.0 {
                entry.slow_duration = Some(slow);
            }
        }

        match cl_type {
            DotaCombatlogTypes::DotaCombatlogPurchase => {
                if let Some(v) = cle.value {
                    entry.valuename =
                        Self::lookup_string_table(ctx, "CombatLogNames", v as i32).map(|s| s.into());
                }
            }
            DotaCombatlogTypes::DotaCombatlogGold => {
                entry.gold_reason = cle.gold_reason.map(|v| v as i32);
            }
            DotaCombatlogTypes::DotaCombatlogXp => {
                entry.xp_reason = cle.xp_reason.map(|v| v as i32);
            }
            _ => {}
        }

        self.combat_log.annotate(&mut entry, &self.name_to_slot);

        if cl_type == DotaCombatlogTypes::DotaCombatlogGameState {
            let val = cle.value.unwrap_or_default();
            if val == 6 {
                self.post_game = true;
            }
            if val == 5 && self.game_start_time == 0 {
                self.game_start_time = entry.time;
                self.flush_log_buffer()?;
            }
        }

        if (0..=18).contains(&cl_ord) {
            self.emit(entry)?;
        }
        Ok(())
    }

    fn handle_file_info(&mut self, ctx: &Context, file_info: CDemoFileInfo) -> Result<()> {
        self.final_tick = ctx.tick().max(0) as u32;

        let mut cosmetics_entry = Entry::new(0);
        cosmetics_entry.r#type = Some("cosmetics".into());
        cosmetics_entry.key = Some(serde_json::to_string(&self.cosmetics_map)?);
        self.emit(cosmetics_entry)?;

        let mut dota_plus_entry = Entry::new(0);
        dota_plus_entry.r#type = Some("dotaplus".into());
        dota_plus_entry.key = Some(serde_json::to_string(&self.dota_plus_xp_map)?);
        self.emit(dota_plus_entry)?;

        let mut epilogue_entry = Entry::new(0);
        epilogue_entry.r#type = Some("epilogue".into());
        let epilogue_json = serde_json::json!({
            "playback_time": file_info.playback_time,
            "playback_ticks": file_info.playback_ticks,
            "playback_frames": file_info.playback_frames,
            "game_info": file_info.game_info.as_ref().and_then(|g| g.dota.as_ref()).map(|d| {
                serde_json::json!({
                    "dota": {
                        "match_id": d.match_id,
                        "game_mode": d.game_mode,
                        "game_winner": d.game_winner,
                        "end_time": d.end_time,
                    }
                })
            }),
        });
        epilogue_entry.key = Some(epilogue_json.to_string());
        self.emit(epilogue_entry)?;

        self.epilogue = true;
        self.flush_log_buffer()?;
        Ok(())
    }
}

impl Visitor for &mut OpenDotaVisitor {
    fn on_cmd(&mut self, ctx: &Context, cmd_header: &CmdHeader, data: &[u8]) -> Result<()> {
        let tick = cmd_header.tick;
        if tick >= 0 && tick != self.last_tick {
            let prev_tick = self.last_tick;
            // Flush any lingering combat-log events from the previous tick.
            self.flush_combat_log(ctx)?;
            self.last_tick = tick;
            self.on_tick_start(ctx, tick)?;
            // Clarity flushes ward events on synthetic ticks (gaps between recorded ticks)
            // after OnTickStart has updated game_time from net_tick.
            if prev_tick >= 0 && tick > prev_tick + 1 {
                self.flush_wards(ctx)?;
            }
        }

        match cmd_header.cmd {
            EDemoCommands::DemSendTables => {
                self.resolve_send_tables(data);
            }
            EDemoCommands::DemClassInfo => {
                if self.class_names.is_empty() {
                    if let Ok(info) = CDemoClassInfo::decode(data) {
                        for cls in info.classes {
                            if let Some(name) = cls.network_name {
                                let h = fxhash::hash_bytes(name.as_bytes());
                                if let Some(suffix) = name.strip_prefix("CDOTA_Item_") {
                                    let is_token =
                                        name.starts_with("CDOTA_Item_Tier") && name.ends_with("Token");
                                    self.item_classes
                                        .insert(h, (suffix.to_string().into_boxed_str(), is_token));
                                }
                                self.class_names.insert(h, name.into_boxed_str());
                            }
                        }
                    }
                }
            }
            EDemoCommands::DemFileInfo => {
                self.flush_tick_end(ctx)?;
                let info = CDemoFileInfo::decode(data)?;
                self.handle_file_info(ctx, info)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn on_packet(&mut self, ctx: &Context, packet_type: u32, data: &[u8]) -> Result<()> {
        match packet_type {
            PKT_NET_TICK => {
                if let Ok(msg) = CnetMsgTick::decode(data) {
                    if let Some(t) = msg.tick {
                        self.net_tick = t;
                    }
                }
            }
            PKT_SVC_SERVER_INFO => {
                if let Ok(msg) = CsvcMsgServerInfo::decode(data) {
                    if let Some(dir) = msg.game_dir.as_deref() {
                        let b = parse_game_build(dir);
                        if b > 0 {
                            self.game_build = b;
                        }
                    }
                }
            }
            PKT_GE_LIST => {
                if let Ok(list) = CMsgSource1LegacyGameEventList::decode(data) {
                    for desc in list.descriptors {
                        if desc.name.as_deref() == Some("dota_combatlog") {
                            let mut idx = LegacyCombatLogIndices {
                                event_id: desc.eventid.unwrap_or(-1),
                                ..Default::default()
                            };
                            for (i, k) in desc.keys.iter().enumerate() {
                                match k.name.as_deref().unwrap_or("") {
                                    "type" => idx.type_idx = Some(i),
                                    "sourcename" => idx.source_name_idx = Some(i),
                                    "targetname" => idx.target_name_idx = Some(i),
                                    "attackername" => idx.attacker_name_idx = Some(i),
                                    "inflictorname" => idx.inflictor_name_idx = Some(i),
                                    "attackerillusion" => idx.attacker_illusion_idx = Some(i),
                                    "targetillusion" => idx.target_illusion_idx = Some(i),
                                    "value" => idx.value_idx = Some(i),
                                    "health" => idx.health_idx = Some(i),
                                    "timestamp" => idx.timestamp_idx = Some(i),
                                    "targetsourcename" => idx.target_source_name_idx = Some(i),
                                    "attackerhero" => idx.attacker_hero_idx = Some(i),
                                    "targethero" => idx.target_hero_idx = Some(i),
                                    "ability_level" => idx.ability_level_idx = Some(i),
                                    "gold_reason" => idx.gold_reason_idx = Some(i),
                                    "xp_reason" => idx.xp_reason_idx = Some(i),
                                    _ => {}
                                }
                            }
                            self.legacy_cl = Some(idx);
                            break;
                        }
                    }
                }
            }
            PKT_GE_EVENT => {
                if let Some(ref lcl) = self.legacy_cl {
                    if let Ok(ev) = CMsgSource1LegacyGameEvent::decode(data) {
                        if ev.eventid == Some(lcl.event_id) {
                            let cle = CMsgDotaCombatLogEntry {
                                r#type: ge_key_i32(&ev.keys, lcl.type_idx),
                                damage_source_name: ge_key_u32(&ev.keys, lcl.source_name_idx),
                                target_name: ge_key_u32(&ev.keys, lcl.target_name_idx),
                                attacker_name: ge_key_u32(&ev.keys, lcl.attacker_name_idx),
                                inflictor_name: ge_key_u32(&ev.keys, lcl.inflictor_name_idx),
                                is_attacker_illusion: ge_key_bool(&ev.keys, lcl.attacker_illusion_idx),
                                is_target_illusion: ge_key_bool(&ev.keys, lcl.target_illusion_idx),
                                value: ge_key_u32(&ev.keys, lcl.value_idx),
                                health: ge_key_i32(&ev.keys, lcl.health_idx),
                                timestamp: ge_key_f32(&ev.keys, lcl.timestamp_idx),
                                target_source_name: ge_key_u32(&ev.keys, lcl.target_source_name_idx),
                                is_attacker_hero: ge_key_bool(&ev.keys, lcl.attacker_hero_idx),
                                is_target_hero: ge_key_bool(&ev.keys, lcl.target_hero_idx),
                                ability_level: ge_key_u32(&ev.keys, lcl.ability_level_idx),
                                gold_reason: ge_key_u32(&ev.keys, lcl.gold_reason_idx),
                                xp_reason: ge_key_u32(&ev.keys, lcl.xp_reason_idx),
                                ..Default::default()
                            };
                            self.pending_combat_log.push(cle);
                        }
                    }
                }
            }
            PKT_DOTA_COMBAT_LOG => {
                if let Ok(cle) = CMsgDotaCombatLogEntry::decode(data) {
                    self.pending_combat_log.push(cle);
                }
            }
            PKT_DOTA_UNIT_ORDERS => {
                if let Ok(order) = CdotaUserMsgSpectatorPlayerUnitOrders::decode(data) {
                    let mut entry = Entry::new(self.game_time);
                    entry.r#type = Some("actions".into());
                    let ent_idx = order.entindex.unwrap_or(-1);
                    if let Some(entity) = ctx.entities().and_then(|e| e.get(&ent_idx)) {
                        entry.slot = self.get_player_slot(entity);
                    }
                    entry.key = Some(order.order_type.unwrap_or(0).to_string());
                    self.emit(entry)?;
                }
            }
            PKT_DOTA_LOCATION_PING => {
                if let Ok(ping) = CdotaUserMsgLocationPing::decode(data) {
                    self.ping_count += 1;
                    let max_pings = if self.opts.max_pings == 0 {
                        DEFAULT_MAX_PINGS
                    } else {
                        self.opts.max_pings
                    };
                    if self.ping_count > max_pings {
                        return Ok(());
                    }
                    let mut entry = Entry::new(self.game_time);
                    entry.r#type = Some("pings".into());
                    entry.slot = Some(ping.player_id.unwrap_or(-1));
                    self.emit(entry)?;
                }
            }
            PKT_DOTA_CHAT_EVENT => {
                if let Ok(event) = CdotaUserMsgChatEvent::decode(data) {
                    let mut entry = Entry::new(self.game_time);
                    let kind = DotaChatMessage::try_from(event.r#type)
                        .map(|m| m.as_str_name().to_string())
                        .unwrap_or_else(|_| format!("CHAT_MESSAGE_{}", event.r#type));
                    entry.r#type = Some(kind);
                    entry.player1 = Some(event.playerid_1.unwrap_or(-1));
                    entry.player2 = Some(event.playerid_2.unwrap_or(-1));
                    entry.value = Some(event.value.unwrap_or(0) as i32);
                    self.emit(entry)?;
                }
            }
            PKT_DOTA_CHAT_MESSAGE => {
                if let Ok(event) = ChatMessageLossy::decode(data) {
                    let mut entry = Entry::new(self.game_time);
                    let ch = event.channel_type.unwrap_or(0);
                    entry.r#type = Some(if ch == 11 {
                        "chat".into()
                    } else {
                        ch.to_string()
                    });
                    entry.slot = Some(event.source_player_id.unwrap_or(-1));
                    entry.key = Some(
                        event
                            .message_text
                            .map(|b| String::from_utf8_lossy(&b).into_owned())
                            .unwrap_or_default(),
                    );
                    self.emit(entry)?;
                }
            }
            PKT_DOTA_CHAT_WHEEL => {
                if let Ok(event) = CdotaUserMsgChatWheel::decode(data) {
                    let mut entry = Entry::new(self.game_time);
                    entry.r#type = Some("chatwheel".into());
                    entry.slot = Some(event.player_id.unwrap_or(-1));
                    entry.key = Some(event.chat_message_id.unwrap_or(u32::MAX).to_string());
                    self.emit(entry)?;
                }
            }
            PKT_UM_SAY_TEXT2 => {
                if let Ok(msg) = SayText2Lossy::decode(data) {
                    let mut entry = Entry::new(self.game_time);
                    entry.r#type = Some("chat".into());
                    entry.unit = Some(
                        msg.param1
                            .map(|b| String::from_utf8_lossy(&b).into_owned())
                            .unwrap_or_default(),
                    );
                    entry.key = Some(
                        msg.param2
                            .map(|b| String::from_utf8_lossy(&b).into_owned())
                            .unwrap_or_default(),
                    );
                    let ent_idx = msg.entityindex.unwrap_or(-1);
                    if let Some(ent) = ctx.entities().and_then(|e| e.get(&ent_idx)) {
                        entry.slot = self.get_player_slot(ent);
                    }
                    self.emit(entry)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn on_entity(
        &mut self,
        ctx: &Context,
        delta: DeltaHeader,
        entity: &Entity,
    ) -> Result<()> {
        let hash = entity.serializer().serializer_name.hash;
        let idx = entity.index();

        if delta == DeltaHeader::CREATE {
            if let Some((ward_class, event)) = self.wards.on_entity_created(entity) {
                self.emit_ward(ctx, entity, ward_class, event)?;
                return Ok(());
            }
            if hash == HASH_GAME_RULES {
                self.game_rules_idx = Some(idx);
                return Ok(());
            } else if hash == HASH_PLAYER_RESOURCE {
                self.player_resource_idx = Some(idx);
                self.pr_dirty = true;
                return Ok(());
            } else if hash == HASH_DATA_DIRE {
                self.data_dire_idx = Some(idx);
                return Ok(());
            } else if hash == HASH_DATA_RADIANT {
                self.data_radiant_idx = Some(idx);
                return Ok(());
            }
        } else if delta == DeltaHeader::UPDATE {
            self.wards.on_entity_updated(entity);
            if hash == HASH_PLAYER_RESOURCE {
                self.pr_dirty = true;
            }
            return Ok(());
        } else if delta == DeltaHeader::DELETE {
            self.wards.on_entity_deleted(entity);
            if self.game_rules_idx == Some(idx) {
                self.game_rules_idx = None;
            } else if self.player_resource_idx == Some(idx) {
                self.player_resource_idx = None;
                self.pr_dirty = false;
            } else if self.data_dire_idx == Some(idx) {
                self.data_dire_idx = None;
            } else if self.data_radiant_idx == Some(idx) {
                self.data_radiant_idx = None;
            }
            return Ok(());
        } else {
            return Ok(());
        }

        // Created non-singleton entities: cosmetics + neutral tokens/items.
        if hash == HASH_WEARABLE_ITEM {
            if let (Some(account_id), Some(item_def_idx)) = (
                get_u64_any(entity, &self.props.account_id),
                get_i32_any(entity, &self.props.item_def_idx),
            ) {
                if account_id > 0 {
                    let account_id64 = 76561197960265728u64 + account_id;
                    if let Some(&player_slot) = self.steam_id_to_player_slot.get(&account_id64) {
                        self.cosmetics_map.insert(item_def_idx, player_slot);
                    }
                }
            }
            return Ok(());
        }

        if let Some((suffix, is_token)) = self.item_classes.get(&hash) {
            let key_str = suffix.to_string();
            if *is_token {
                let mut entry = Entry::new(self.game_time);
                entry.r#type = Some("neutral_token".into());
                entry.slot = self.get_player_slot(entity);
                entry.key = Some(key_str);
                self.emit(entry)?;
                return Ok(());
            }
            let active_drop = get_bool(entity, K_NEUTRAL_ACTIVE_DROP);
            let passive_drop = get_bool(entity, K_NEUTRAL_PASSIVE_DROP);
            let drop_team = get_i32(entity, K_NEUTRAL_DROP_TEAM).unwrap_or(0);
            if drop_team != 0
                && (active_drop.unwrap_or(false) || passive_drop.unwrap_or(false))
            {
                let mut entry = Entry::new(self.game_time);
                entry.r#type = Some("neutral_item_history".into());
                entry.slot = self.get_player_slot(entity);
                entry.key = Some(key_str);
                entry.is_neutral_active_drop = active_drop;
                entry.is_neutral_passive_drop = passive_drop;
                self.emit(entry)?;
            }
        }
        Ok(())
    }

    fn on_tick_end(&mut self, ctx: &Context) -> Result<()> {
        self.flush_combat_log(ctx)
    }
}

pub fn parse_reader<R: Read + Send + 'static>(
    reader: R,
    opts: ParseOptions,
) -> Result<(Vec<u8>, ParseStats)> {
    let start = Instant::now();
    let decompressed = wrap_decompression(reader)?;
    let demo = StreamingDemo::start_reading(decompressed)?;
    let mut visitor = OpenDotaVisitor::new(opts);

    {
        let mut parser = Parser::from_stream_with_visitor(demo, &mut visitor)?;
        parser.run_to_end()?;
    }

    visitor.flush_log_buffer()?;

    let out_bytes = if opts.blob {
        if !visitor.epilogue {
            bail!("no epilogue found in replay");
        }
        let blob = create_parsed_data_blob(&visitor.final_entries);
        serde_json::to_vec(&blob)?
    } else if let Some(mut bw) = visitor.ndjson_out.take() {
        bw.flush()?;
        bw.into_inner()?
    } else {
        Vec::new()
    };

    let stats = ParseStats {
        entries: visitor.entry_count,
        game_build: visitor.game_build,
        final_tick: visitor.final_tick,
        game_start_time: visitor.game_start_time,
        epilogue_seen: visitor.epilogue,
        duration_ms: start.elapsed().as_secs_f64() * 1000.0,
        type_counts: visitor.type_counts.take(),
    };
    Ok((out_bytes, stats))
}
