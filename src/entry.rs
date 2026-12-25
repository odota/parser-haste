use serde::{Deserialize, Serialize};

#[serde_with::skip_serializing_none]
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
pub struct Entry {
    pub time: i32,
    pub r#type: Option<String>,
    pub team: Option<i32>,
    pub unit: Option<String>,
    pub key: Option<String>,
    pub value: Option<i32>,
    pub slot: Option<i32>,
    pub player_slot: Option<i32>,
    pub player1: Option<i32>,
    pub player2: Option<i32>,
    pub attackername: Option<String>,
    pub targetname: Option<String>,
    pub sourcename: Option<String>,
    pub targetsourcename: Option<String>,
    pub attackerhero: Option<bool>,
    pub targethero: Option<bool>,
    pub attackerillusion: Option<bool>,
    pub targetillusion: Option<bool>,
    pub abilitylevel: Option<i32>,
    pub inflictor: Option<String>,
    pub gold_reason: Option<i32>,
    pub xp_reason: Option<i32>,
    pub valuename: Option<String>,
    pub gold: Option<i32>,
    pub lh: Option<i32>,
    pub xp: Option<i32>,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub z: Option<f32>,
    pub stuns: Option<f32>,
    pub hero_id: Option<i32>,
    pub itemslot: Option<i32>,
    pub charges: Option<i32>,
    pub secondary_charges: Option<i32>,
    pub life_state: Option<i32>,
    pub level: Option<i32>,
    pub kills: Option<i32>,
    pub deaths: Option<i32>,
    pub assists: Option<i32>,
    pub denies: Option<i32>,
    pub entityleft: Option<bool>,
    pub ehandle: Option<i32>,
    pub obs_placed: Option<i32>,
    pub sen_placed: Option<i32>,
    pub creeps_stacked: Option<i32>,
    pub camps_stacked: Option<i32>,
    pub rune_pickups: Option<i32>,
    pub repicked: Option<bool>,
    pub randomed: Option<bool>,
    pub pred_vict: Option<bool>,
    pub stun_duration: Option<f32>,
    pub slow_duration: Option<f32>,
    pub tracked_death: Option<bool>,
    pub greevils_greed_stack: Option<i32>,
    pub tracked_sourcename: Option<String>,
    pub firstblood_claimed: Option<i32>,
    pub teamfight_participation: Option<f32>,
    pub towers_killed: Option<i32>,
    pub roshans_killed: Option<i32>,
    pub observers_placed: Option<i32>,
    pub draft_order: Option<i32>,
    pub pick: Option<bool>,
    pub draft_active_team: Option<i32>,
    pub draft_extime0: Option<i32>,
    pub draft_extime1: Option<i32>,
    pub networth: Option<i32>,
    pub stage: Option<i32>,
    pub variant: Option<i32>,
    pub facet_hero_id: Option<i32>,
    pub hero_damage: Option<i32>,
    pub tower_damage: Option<i32>,
    pub tick: Option<i32>,
    pub assist_slots: Option<Vec<i32>>,
    pub max: Option<bool>,
    pub event: Option<String>,
    pub killer: Option<i32>,
    #[serde(skip_serializing)]
    pub hero_inventory: Option<Vec<Item>>,
    #[serde(rename = "isNeutralActiveDrop")]
    pub is_neutral_active_drop: Option<bool>,
    #[serde(rename = "isNeutralPassiveDrop")]
    pub is_neutral_passive_drop: Option<bool>,
}

impl Entry {
    #[inline]
    pub fn new(time: i32) -> Self {
        Entry {
            time,
            ..Default::default()
        }
    }
}

#[derive(Default, Serialize, Deserialize, Debug, Clone)]
pub struct Item {
    pub id: String,
    pub slot: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_charges: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_secondary_charges: Option<i32>,
}

#[derive(Default, Debug, Clone)]
pub struct Ability {
    pub id: String,
    pub level: i32,
}
