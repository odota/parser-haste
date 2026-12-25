use std::collections::VecDeque;

use hashbrown::HashMap;
use haste::entities::{Entity, fkey_from_path};
use haste::fxhash;
use haste::valveprotos::dota2::DotaCombatlogTypes;

const OBS_WARD_HASH: u64 = fxhash::hash_bytes(b"CDOTA_NPC_Observer_Ward");
const SEN_WARD_HASH: u64 = fxhash::hash_bytes(b"CDOTA_NPC_Observer_Ward_TrueSight");
const LIFE_STATE_KEY: u64 = fkey_from_path(&["m_lifeState"]);

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum WardClass {
    Observer,
    Sentry,
}

#[derive(Debug, Eq, PartialEq, Clone)]
pub enum WardEvent {
    Placed,
    Killed(Box<str>),
    Expired,
}

impl WardClass {
    pub fn from_target_name(value: &str) -> Option<Self> {
        match value {
            "npc_dota_observer_wards" => Some(WardClass::Observer),
            "npc_dota_sentry_wards" => Some(WardClass::Sentry),
            _ => None,
        }
    }

    #[inline]
    pub fn from_serializer_hash(hash: u64) -> Option<Self> {
        if hash == OBS_WARD_HASH {
            Some(WardClass::Observer)
        } else if hash == SEN_WARD_HASH {
            Some(WardClass::Sentry)
        } else {
            None
        }
    }
}

#[derive(Debug)]
struct PendingEvent {
    entity_idx: i32,
    ward_class: WardClass,
    life_state: i32,
}

pub struct WardTracker {
    pending_events: VecDeque<PendingEvent>,
    current_life_state: HashMap<i32, i32>,
    obs_killers: VecDeque<Box<str>>,
    sen_killers: VecDeque<Box<str>>,
}

impl Default for WardTracker {
    fn default() -> Self {
        Self {
            pending_events: VecDeque::new(),
            current_life_state: HashMap::new(),
            obs_killers: VecDeque::new(),
            sen_killers: VecDeque::new(),
        }
    }
}

impl WardTracker {
    #[inline]
    pub fn on_entity_created(&mut self, entity: &Entity) -> Option<(WardClass, WardEvent)> {
        let ward_class =
            WardClass::from_serializer_hash(entity.serializer().serializer_name.hash)?;
        let idx = entity.index();
        self.current_life_state.remove(&idx);
        let life_state = entity
            .get_value::<u64>(&LIFE_STATE_KEY)
            .map(|v| v as i32)
            .or_else(|| entity.get_value::<i64>(&LIFE_STATE_KEY).map(|v| v as i32))?;
        let event = self.process_life_state_change(idx, ward_class, life_state)?;
        Some((ward_class, event))
    }

    #[inline]
    pub fn on_entity_updated(&mut self, entity: &Entity) {
        let Some(ward_class) =
            WardClass::from_serializer_hash(entity.serializer().serializer_name.hash)
        else {
            return;
        };
        let life_state = entity
            .get_value::<u64>(&LIFE_STATE_KEY)
            .map(|v| v as i32)
            .or_else(|| entity.get_value::<i64>(&LIFE_STATE_KEY).map(|v| v as i32));
        if let Some(ls) = life_state {
            self.pending_events.push_back(PendingEvent {
                entity_idx: entity.index(),
                ward_class,
                life_state: ls,
            });
        }
    }

    #[inline]
    pub fn on_entity_deleted(&mut self, entity: &Entity) {
        if WardClass::from_serializer_hash(entity.serializer().serializer_name.hash).is_some() {
            self.current_life_state.remove(&entity.index());
        }
    }

    #[inline]
    fn process_life_state_change(
        &mut self,
        entity_idx: i32,
        ward_class: WardClass,
        new_state: i32,
    ) -> Option<WardEvent> {
        let old_state = *self.current_life_state.get(&entity_idx).unwrap_or(&2);
        self.current_life_state.insert(entity_idx, new_state);
        if old_state != new_state {
            if new_state == 0 {
                return Some(WardEvent::Placed);
            } else if new_state == 1 {
                let killer = match ward_class {
                    WardClass::Observer => self.obs_killers.pop_front(),
                    WardClass::Sentry => self.sen_killers.pop_front(),
                };
                return Some(match killer {
                    Some(k) => WardEvent::Killed(k),
                    None => WardEvent::Expired,
                });
            }
        }
        None
    }

    #[inline]
    pub fn on_combat_log_death(&mut self, cl_type: DotaCombatlogTypes, target: &str, killer: &str) {
        if cl_type != DotaCombatlogTypes::DotaCombatlogDeath {
            return;
        }
        match WardClass::from_target_name(target) {
            Some(WardClass::Observer) => self.obs_killers.push_back(killer.into()),
            Some(WardClass::Sentry) => self.sen_killers.push_back(killer.into()),
            None => {}
        }
    }

    /// Drains pending ward lifecycle transitions at tick end and returns
    /// `(entity_idx, ward_class, event)` tuples.
    pub fn drain_tick_end(&mut self) -> Vec<(i32, WardClass, WardEvent)> {
        let mut out = Vec::new();
        while let Some(ev) = self.pending_events.pop_front() {
            if let Some(event) =
                self.process_life_state_change(ev.entity_idx, ev.ward_class, ev.life_state)
            {
                out.push((ev.entity_idx, ev.ward_class, event));
            }
        }
        out
    }
}
