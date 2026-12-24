/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Using an item on oneself.
//!
//! A use takes the item's time, then spends one application or draws on
//! its pool. The item finds its own target: the worst condition it
//! treats, else the most damaged zone that is not destroyed. With nothing
//! to treat it does not start. Sprinting, or moving the item, cancels it.
//!
//! What a use leaves behind for a while (no pain, quicker recovery, a
//! come-down later) goes into one list, [`Effects`], which is stepped
//! every frame and gives the [`Boosts`] and the numbness of the moment.

use bevy::prelude::*;

use super::needs::{Boosts, Needs, Vitals};
use crate::{
    character::health::{Condition, Health, HealthRules, Zone},
    inventory::{
        Definitions, Items,
        defs::{DefId, Effect, Lasting, Use},
        instance::{Charge, Holder, ItemId, Location},
    },
    player::{Locomotion, Player},
};

/// Asks for an item to be used. Anything may write it: the Gear screen,
/// a Quick Use key.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct UseItem(pub ItemId);

/// What came of a use, in a few words, for whoever shows such things.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct UseSaid {
    /// Short and in sentence case: "Gauze used", "Hands full".
    pub text: String,
    /// The use never began or came to nothing, and this is why.
    pub refused: bool,
}

/// What a use is aimed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// A zone of the body.
    Zone(Zone),
    /// The body as a whole: something swallowed or injected.
    Body,
}

/// The share of its health a zone has left.
fn share(health: &Health, rules: &HealthRules, zone: Zone) -> f32 {
    health.zone(zone).health / rules.most(zone)
}

/// The zone with the least of its health left among those `wanted` picks.
fn worst(health: &Health, rules: &HealthRules, wanted: impl Fn(Zone) -> bool) -> Option<Zone> {
    Zone::ALL
        .into_iter()
        .filter(|zone| wanted(*zone))
        .min_by(|a, b| share(health, rules, *a).total_cmp(&share(health, rules, *b)))
}

/// What a use of this kind would treat now, if anything.
pub fn aim(usage: &Use, health: &Health, rules: &HealthRules) -> Option<Aim> {
    let does = |effect: Effect| usage.effects.contains(&effect);
    // The worst first: a heavy bleed, a light one, a fracture.
    let treated = [
        (Effect::StopHeavyBleed, Condition::HeavyBleed),
        (Effect::StopLightBleed, Condition::LightBleed),
        (Effect::FixFracture, Condition::Fracture),
    ];
    for (effect, condition) in treated {
        if does(effect)
            && let Some(zone) = worst(health, rules, |zone| health.has(zone, condition))
        {
            return Some(Aim::Zone(zone));
        }
    }
    if does(Effect::Heal)
        && let Some(zone) = worst(health, rules, |zone| {
            !health.destroyed(zone) && health.zone(zone).health < rules.most(zone)
        })
    {
        return Some(Aim::Zone(zone));
    }
    usage
        .effects
        .iter()
        .any(|effect| {
            matches!(
                effect,
                Effect::Vitals { .. } | Effect::Timed { .. } | Effect::After { .. }
            )
        })
        .then_some(Aim::Body)
}

/// What an active effect does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// Holds while it lasts.
    Lasting(Lasting),
    /// Happens once, when its wait is over.
    Change { hydration: f32, energy: f32 },
}

/// One effect at work, or waiting to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Active {
    /// The kind of item it came from.
    pub from: DefId,
    pub what: What,
    /// Seconds until it starts.
    pub wait: f32,
    /// Seconds it then lasts.
    pub left: f32,
}

/// Everything at work in the player: timed effects and after-effects
/// alike.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Effects(pub Vec<Active>);

impl Effects {
    /// Advances by `seconds`. Applies what comes due to the vitals, drops
    /// what has run out, and says what holds now: the boosts, and whether
    /// pain is numbed.
    pub fn step(&mut self, seconds: f32, vitals: &mut Vitals, needs: Needs) -> (Boosts, bool) {
        let mut boosts = Boosts::default();
        let mut numbed = false;
        self.0.retain_mut(|active| {
            if active.wait > 0.0 {
                active.wait -= seconds;
                if active.wait > 0.0 {
                    return true;
                }
            }
            match active.what {
                What::Change { hydration, energy } => {
                    change(vitals, needs, hydration, energy);
                    false
                }
                What::Lasting(lasting) => {
                    match lasting {
                        Lasting::NoPain => numbed = true,
                        Lasting::StaminaRecovery(times) => boosts.recovery *= times,
                        Lasting::StaminaPool(more) => boosts.pool += more,
                        Lasting::CarryLimit(more) => boosts.limits += more,
                    }
                    active.left -= seconds;
                    active.left > 0.0
                }
            }
        });
        (boosts, numbed)
    }
}

fn change(vitals: &mut Vitals, needs: Needs, hydration: f32, energy: f32) {
    vitals.hydration = (vitals.hydration + hydration).clamp(0.0, needs.hydration.most);
    vitals.energy = (vitals.energy + energy).clamp(0.0, needs.energy.most);
}

/// Everything of the player a use works on.
pub struct Patient<'a> {
    pub health: &'a mut Health,
    pub rules: &'a HealthRules,
    pub vitals: &'a mut Vitals,
    pub needs: Needs<'a>,
    pub effects: &'a mut Effects,
}

/// One application of `usage`, from an item of kind `from` that has
/// `charge` left, at `aim`. Returns how much of a pool it drew.
pub fn apply(usage: &Use, from: DefId, charge: Charge, aim: Aim, patient: Patient) -> f32 {
    let Patient {
        health,
        rules,
        vitals,
        needs,
        effects,
    } = patient;
    // A second dose takes the place of the first's lasting effects; what
    // the first still has coming, comes.
    effects
        .0
        .retain(|active| active.from != from || matches!(active.what, What::Change { .. }));
    let mut drawn = 0.0;
    // The bleeds first, then the healing.
    for effect in &usage.effects {
        let stops = match effect {
            Effect::StopLightBleed => Condition::LightBleed,
            Effect::StopHeavyBleed => Condition::HeavyBleed,
            Effect::FixFracture => Condition::Fracture,
            _ => continue,
        };
        if let Aim::Zone(zone) = aim {
            health.set(zone, stops, false);
        }
    }
    for effect in &usage.effects {
        match *effect {
            Effect::StopLightBleed | Effect::StopHeavyBleed | Effect::FixFracture => {}
            Effect::Heal => {
                if let (Aim::Zone(zone), Charge::Pool(left)) = (aim, charge) {
                    drawn += health.heal(rules, zone, left - drawn);
                }
            }
            Effect::Vitals { hydration, energy } => change(vitals, needs, hydration, energy),
            Effect::Timed {
                what,
                seconds,
                delay,
            } => effects.0.push(Active {
                from,
                what: What::Lasting(what),
                wait: delay,
                left: seconds,
            }),
            Effect::After {
                delay,
                hydration,
                energy,
            } => effects.0.push(Active {
                from,
                what: What::Change { hydration, energy },
                wait: delay,
                left: 0.0,
            }),
        }
    }
    drawn
}

/// A use under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InUse {
    pub item: ItemId,
    /// Where the item was when the use began: moved, the use is off.
    at: Location,
    pub done: f32,
    pub seconds: f32,
}

impl InUse {
    /// How far along, 0 to 1.
    pub fn progress(&self) -> f32 {
        (self.done / self.seconds.max(f32::EPSILON)).clamp(0.0, 1.0)
    }
}

/// What the player is using, if anything.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Using(pub Option<InUse>);

type User<'a> = (
    &'a Holder,
    &'a Locomotion,
    &'a mut Using,
    &'a mut Health,
    &'a mut Vitals,
    &'a mut Effects,
);

/// Starts, runs, cancels and finishes the use of an item.
#[allow(clippy::too_many_arguments)]
pub(in crate::player) fn treat(
    time: Res<Time>,
    rules: Res<HealthRules>,
    vitals_rules: Res<super::VitalsRules>,
    defs: Res<Definitions>,
    mut items: ResMut<Items>,
    mut asked: MessageReader<UseItem>,
    mut said: MessageWriter<UseSaid>,
    mut player: Single<User, With<Player>>,
) {
    let (holder, locomotion, using, health, vitals, effects) = &mut *player;
    let mut tell = |text: String, refused: bool| {
        said.write(UseSaid { text, refused });
    };
    let mut refuse = |why: &str| tell(why.to_owned(), true);

    for UseItem(id) in asked.read().copied() {
        let Some(item) = items.get(id).cloned() else {
            continue;
        };
        let def = defs.get(item.def);
        let Some(usage) = &def.usage else {
            continue;
        };
        if !items.carried(id, **holder) || health.dead() {
            continue;
        }
        if using.0.is_some() {
            refuse("Busy");
        } else if locomotion.sprinting {
            refuse("Not while sprinting");
        } else if items.in_hands(**holder).is_some() {
            refuse("Hands full");
        } else if aim(usage, health, &rules).is_none() {
            refuse("Nothing to treat");
        } else {
            using.0 = Some(InUse {
                item: id,
                at: item.loc,
                done: 0.0,
                seconds: usage.seconds,
            });
        }
    }

    let Some(mut now) = using.0 else {
        return;
    };
    let item = items
        .get(now.item)
        .cloned()
        .filter(|item| item.loc == now.at);
    let Some((item, usage)) =
        item.and_then(|item| defs.get(item.def).usage.as_ref().map(|usage| (item, usage)))
    else {
        // Moved, dropped or gone.
        using.0 = None;
        return;
    };
    let label = &defs.get(item.def).label;
    if locomotion.sprinting || health.dead() {
        using.0 = None;
        tell("Cancelled".to_owned(), false);
        return;
    }
    now.done += time.delta_secs();
    if now.done < now.seconds {
        using.0 = Some(now);
        return;
    }
    using.0 = None;
    // What it was for may have gone meanwhile.
    let Some(aim) = aim(usage, health, &rules) else {
        refuse("Nothing to treat");
        return;
    };
    let drawn = apply(
        usage,
        item.def,
        item.charge,
        aim,
        Patient {
            health,
            rules: &rules,
            vitals,
            needs: vitals_rules.needs(),
            effects,
        },
    );
    items.spend(now.item, drawn);
    items.remove_spent(now.item);
    tell(format!("{label} used"), false);
}

/// Steps what is at work in the player and keeps the boosts and the
/// numbness those of the moment.
pub(in crate::player) fn work(
    time: Res<Time>,
    rules: Res<super::VitalsRules>,
    mut player: Single<(&mut Effects, &mut Vitals, &mut Boosts, &mut Health), With<Player>>,
) {
    let (effects, vitals, boosts, health) = &mut *player;
    if effects.0.is_empty() && **boosts == Boosts::default() && !health.numbed {
        return;
    }
    let mut after = **vitals;
    let (now, numbed) =
        effects
            .bypass_change_detection()
            .step(time.delta_secs(), &mut after, rules.needs());
    if **vitals != after {
        **vitals = after;
    }
    if **boosts != now {
        **boosts = now;
    }
    if health.numbed != numbed {
        health.numbed = numbed;
    }
}

#[cfg(test)]
mod tests {
    use super::super::VitalsRules;
    use super::*;
    use crate::inventory::defs::Charges;

    struct Body {
        rules: HealthRules,
        vitals_rules: VitalsRules,
        health: Health,
        vitals: Vitals,
        effects: Effects,
    }

    impl Body {
        fn new() -> Self {
            let rules = HealthRules::from_repository();
            let vitals_rules = VitalsRules::from_repository();
            Self {
                health: Health::full(&rules),
                vitals: Vitals::full(vitals_rules.needs()),
                effects: Effects::default(),
                rules,
                vitals_rules,
            }
        }

        fn aim(&self, usage: &Use) -> Option<Aim> {
            aim(usage, &self.health, &self.rules)
        }

        fn apply(&mut self, usage: &Use, charge: Charge) -> f32 {
            let aim = self.aim(usage).expect("something to treat");
            apply(
                usage,
                DefId(0),
                charge,
                aim,
                Patient {
                    health: &mut self.health,
                    rules: &self.rules,
                    vitals: &mut self.vitals,
                    needs: self.vitals_rules.needs(),
                    effects: &mut self.effects,
                },
            )
        }

        fn step(&mut self, seconds: f32) -> (Boosts, bool) {
            self.effects
                .step(seconds, &mut self.vitals, self.vitals_rules.needs())
        }
    }

    fn uses(effects: &[Effect]) -> Use {
        Use {
            seconds: 2.0,
            charges: Charges::Uses(1),
            effects: effects.to_vec(),
        }
    }

    #[test]
    fn nothing_to_treat_does_not_start() {
        let body = Body::new();
        assert_eq!(body.aim(&uses(&[Effect::StopLightBleed])), None);
        assert_eq!(body.aim(&uses(&[Effect::Heal])), None);
        assert_eq!(body.aim(&uses(&[])), None, "an inert item");
    }

    #[test]
    fn a_dressing_stops_the_bleed_it_treats() {
        let mut body = Body::new();
        body.health.set(Zone::LeftArm, Condition::LightBleed, true);
        body.health.set(Zone::RightLeg, Condition::HeavyBleed, true);
        let gauze = uses(&[Effect::StopLightBleed]);
        assert_eq!(body.aim(&gauze), Some(Aim::Zone(Zone::LeftArm)));
        body.apply(&gauze, Charge::Uses(1));
        assert!(!body.health.has(Zone::LeftArm, Condition::LightBleed));
        assert!(body.health.has(Zone::RightLeg, Condition::HeavyBleed));
        assert_eq!(body.aim(&gauze), None, "it does not treat a heavy bleed");
    }

    #[test]
    fn the_worst_condition_comes_first() {
        let mut body = Body::new();
        body.health.set(Zone::LeftArm, Condition::LightBleed, true);
        body.health.set(Zone::Stomach, Condition::HeavyBleed, true);
        let both = uses(&[Effect::StopLightBleed, Effect::StopHeavyBleed]);
        assert_eq!(body.aim(&both), Some(Aim::Zone(Zone::Stomach)));
        // Of two zones with the same condition, the one worse off.
        body.health.set(Zone::Head, Condition::HeavyBleed, true);
        let rules = body.rules;
        body.health.damage(&rules, Zone::Head, 20.0);
        assert_eq!(body.aim(&both), Some(Aim::Zone(Zone::Head)));
    }

    #[test]
    fn a_splint_fixes_a_fracture() {
        let mut body = Body::new();
        body.health.set(Zone::LeftLeg, Condition::Fracture, true);
        let splint = uses(&[Effect::FixFracture]);
        body.apply(&splint, Charge::Uses(1));
        assert!(!body.health.leg_broken());
    }

    #[test]
    fn a_medkit_stops_the_bleed_then_heals_from_its_pool() {
        let mut body = Body::new();
        let rules = body.rules;
        body.health.damage(&rules, Zone::Thorax, 50.0);
        body.health.damage(&rules, Zone::LeftArm, 10.0);
        body.health.set(Zone::LeftArm, Condition::LightBleed, true);
        let kit = Use {
            seconds: 3.0,
            charges: Charges::Pool(220.0),
            effects: vec![Effect::Heal, Effect::StopLightBleed],
        };
        // The bleed is the worst it treats, so the arm is first.
        let drawn = body.apply(&kit, Charge::Pool(220.0));
        assert!(!body.health.has(Zone::LeftArm, Condition::LightBleed));
        assert!((drawn - 10.0).abs() < 1e-4, "{drawn}");
        // Then the most damaged zone, as far as the pool goes.
        assert_eq!(body.aim(&kit), Some(Aim::Zone(Zone::Thorax)));
        let drawn = body.apply(&kit, Charge::Pool(30.0));
        assert!((drawn - 30.0).abs() < 1e-4, "{drawn}");
        let left = rules.most(Zone::Thorax) - body.health.zone(Zone::Thorax).health;
        assert!((left - 20.0).abs() < 1e-4, "{left}");
    }

    #[test]
    fn a_painkiller_numbs_for_its_time_and_costs_at_once() {
        let mut body = Body::new();
        body.health.set(Zone::LeftLeg, Condition::Fracture, true);
        let analgin = uses(&[
            Effect::Timed {
                what: Lasting::NoPain,
                seconds: 80.0,
                delay: 0.0,
            },
            Effect::Vitals {
                hydration: -3.0,
                energy: 0.0,
            },
        ]);
        assert_eq!(body.aim(&analgin), Some(Aim::Body));
        body.apply(&analgin, Charge::Uses(4));
        assert_eq!(body.vitals.hydration, 97.0);
        assert!(body.step(1.0).1);
        assert!(body.step(78.0).1);
        body.step(2.0);
        assert!(!body.step(1.0).1, "worn off");
        assert!(body.effects.0.is_empty());
    }

    #[test]
    fn a_delayed_effect_waits_and_an_after_effect_follows() {
        let mut body = Body::new();
        let sydnocarb = uses(&[
            Effect::Timed {
                what: Lasting::StaminaPool(25.0),
                seconds: 600.0,
                delay: 0.0,
            },
            Effect::Timed {
                what: Lasting::StaminaPool(-25.0),
                seconds: 300.0,
                delay: 600.0,
            },
            Effect::After {
                delay: 900.0,
                hydration: -10.0,
                energy: -10.0,
            },
        ]);
        body.apply(&sydnocarb, Charge::Uses(4));
        assert_eq!(body.step(1.0).0.pool, 25.0);
        assert_eq!(body.step(598.0).0.pool, 25.0);
        body.step(2.0);
        assert_eq!(body.step(1.0).0.pool, -25.0);
        assert_eq!(body.vitals.energy, 100.0);
        body.step(296.0);
        body.step(2.0);
        assert_eq!(body.step(1.0).0, Boosts::default());
        assert_eq!((body.vitals.hydration, body.vitals.energy), (90.0, 90.0));
        assert!(body.effects.0.is_empty());
    }

    #[test]
    fn a_second_dose_replaces_the_first() {
        let mut body = Body::new();
        let adrenaline = uses(&[
            Effect::Timed {
                what: Lasting::StaminaRecovery(2.0),
                seconds: 60.0,
                delay: 0.0,
            },
            Effect::After {
                delay: 60.0,
                hydration: -10.0,
                energy: -10.0,
            },
        ]);
        body.apply(&adrenaline, Charge::Uses(1));
        body.step(30.0);
        body.apply(&adrenaline, Charge::Uses(1));
        assert_eq!(body.step(1.0).0.recovery, 2.0, "not four times");
        body.step(120.0);
        assert_eq!(body.vitals.hydration, 80.0, "both come-downs came");
    }
}
