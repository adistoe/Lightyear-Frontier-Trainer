//! Calculates which buildings would stand without the option for their support.
//!
//! Every building loses stability with the distance to what supports it. The game stores the loss
//! when it connects two buildings, so it says nothing about the normal loss.

use std::collections::HashMap;

use super::buildings::Kind;
use super::engine::{Array, Engine, Missing};
use super::memory::Plain;

/// With the component for the stability
pub const SUPPORTED: Kind<1> = Kind {
    class: "BP_ModularConstruct_C",
    properties: ["ConstructIntegrity"],
};

/// Where the number of an object is that weak pointers use
const OBJECT_INDEX: usize = 0xC;
// The component has more than its properties. `find` checks what it can.
const IS_GROUNDED: usize = 0xE1;
const CENTER: usize = 0xE4;
const INTEGRITY: usize = 0x180;
const SUPPORTERS: usize = 0x190;
const PAIRS: usize = 0x1E0;

/// The least distance that counts
const LEAST_DISTANCE: f32 = 25.0;
const METERS: f32 = 0.01;
/// Protects against endless loops
const MOST_ROUNDS: usize = 10_000;

/// A building that supports another one, as the game stores it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Supporter {
    /// A weak pointer to its component
    object: [u32; 2],
    /// The loss if it is straight above or below
    vertical: f32,
    /// The loss if it is at the side
    horizontal: f32,
    /// Between the two
    slope: f32,
    contact: [f32; 3],
}

// SAFETY: Only numbers.
unsafe impl Plain for Supporter {}

/// The normal losses per meter
#[derive(Clone, Copy, Debug)]
struct Losses {
    above: f32,
    below: f32,
    horizontal: f32,
}

/// What a building stands on.
#[derive(Clone, Debug, Default, PartialEq)]
struct Support {
    /// The stability on the ground, which depends on the kind of building
    most: f32,
    is_grounded: bool,
    /// The numbers of the buildings with the losses to them
    single: Vec<(usize, f32)>,
    /// Two on opposite sides, each with its loss. Together they carry as much as their average.
    pairs: Vec<[(usize, f32); 2]>,
}

#[derive(Clone, Copy)]
pub struct Stability {
    /// The addresses of the scales for a supporter above, below and at the side
    scales: [usize; 3],
    /// The most stability that a building can have
    most: usize,
}

impl Stability {
    /// `settings` is the default object with the settings.
    pub fn find(engine: &Engine, settings: usize) -> Result<Self, Missing> {
        const CLASS: Missing = "Default__ConstructIntegrityComponent";
        let [component] = engine.find_objects([CLASS])?;
        let class = |object| engine.class_of(object).ok_or("class");
        // The second function starts with the number of entries, after the pointer to them.
        if engine.returned_float(component, "GetIntegrity")? != INTEGRITY
            || engine.returned_float(component, "GetNumSupporters")? != SUPPORTERS + 8
        {
            return Err(CLASS);
        }
        let scales = engine.properties_at(
            class(settings)?,
            [
                "AboveIntegrityLossScale",
                "BelowIntegrityLossScale",
                "HorizontalIntegrityLossScale",
            ],
        )?;
        Ok(Self {
            scales: scales.map(|scale| settings + scale),
            most: engine.property(class(component)?, "MaxIntegrity")?,
        })
    }

    /// How many buildings do not stand with this loss per meter. `None` if it cannot be read.
    pub fn falling(&self, engine: &Engine, components: &[usize], loss: f32) -> Option<usize> {
        let [above, below, horizontal] = self.scales.map(|place| engine.memory.read::<f32>(place));
        let losses = Losses {
            above: above? * loss,
            below: below? * loss,
            horizontal: horizontal? * loss,
        };
        let supports = self.read(engine, components, Some(losses))?;
        let falling = integrities(&supports)
            .into_iter()
            .filter(|&integrity| integrity <= 0.0);
        Some(falling.count())
    }

    /// Reads what the buildings stand on, with these losses or with the ones that the game has stored.
    fn read(
        &self,
        engine: &Engine,
        components: &[usize],
        losses: Option<Losses>,
    ) -> Option<Vec<Support>> {
        let memory = engine.memory;
        let indices: Option<Vec<u32>> = components
            .iter()
            .map(|component| memory.read(component + OBJECT_INDEX))
            .collect();
        let numbers: HashMap<u32, usize> = indices?.into_iter().zip(0..).collect();
        let centers: Option<Vec<[f32; 3]>> = components
            .iter()
            .map(|component| memory.read(component + CENTER))
            .collect();
        let centers = centers?;
        let support = |(number, component): (usize, &usize)| {
            let most = memory.read::<f32>(component + self.most)?;
            let supporters = engine.set_entries::<Supporter>(component + SUPPORTERS)?;
            // By their places in the set
            let known: HashMap<usize, (usize, Supporter)> = supporters
                .into_iter()
                .filter_map(|(place, mut supporter)| {
                    let other = *numbers.get(&supporter.object[0])?;
                    if let Some(losses) = losses {
                        (supporter.vertical, supporter.horizontal) =
                            losses.between(centers[number], centers[other]);
                    }
                    (supporter.loss() < most).then_some((place, (other, supporter)))
                })
                .collect();
            let pairs = memory.read::<Array>(component + PAIRS)?;
            let pairs = engine.items::<[u32; 2]>(pairs)?;
            let part = |place: u32| {
                let (other, supporter) = known.get(&(place as usize))?;
                Some((*other, supporter.vertical))
            };
            Some(Support {
                most,
                is_grounded: memory.read::<u8>(component + IS_GROUNDED)? != 0,
                single: known
                    .values()
                    .map(|(other, supporter)| (*other, supporter.loss()))
                    .collect(),
                pairs: pairs
                    .into_iter()
                    .filter_map(|[a, b]| Some([part(a)?, part(b)?]))
                    .collect(),
            })
        };
        components.iter().enumerate().map(support).collect()
    }
}

impl Supporter {
    fn loss(&self) -> f32 {
        self.vertical + (self.horizontal - self.vertical) * self.slope
    }
}

impl Losses {
    /// The vertical and the horizontal loss from a building to its supporter.
    fn between(&self, center: [f32; 3], supporter: [f32; 3]) -> (f32, f32) {
        let [x, y, z] = [0, 1, 2].map(|axis| supporter[axis] - center[axis]);
        let distance = (x * x + y * y + z * z).sqrt().max(LEAST_DISTANCE) * METERS;
        let vertical = if z > 0.0 { self.above } else { self.below };
        (distance * vertical, distance * self.horizontal)
    }
}

/// The stability of every building. It spreads from those on the ground.
fn integrities(supports: &[Support]) -> Vec<f32> {
    let mut values: Vec<f32> = supports
        .iter()
        .map(|support| {
            if support.is_grounded {
                support.most
            } else {
                0.0
            }
        })
        .collect();
    for _ in 0..MOST_ROUNDS {
        let mut has_changed = false;
        for (number, support) in supports.iter().enumerate() {
            if support.is_grounded {
                continue;
            }
            let left = |(other, loss): (usize, f32)| (values[other] - loss).max(0.0);
            let single = support.single.iter().map(|&it| left(it));
            let pairs = support
                .pairs
                .iter()
                .map(|&[a, b]| (left(a) + left(b)) / 2.0);
            let value = single.chain(pairs).fold(0.0, f32::max);
            if value.min(support.most) > values[number] {
                values[number] = value.min(support.most);
                has_changed = true;
            }
        }
        if !has_changed {
            break;
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::super::buildings::Buildings;
    use super::super::inventory::Game;
    use super::*;

    const MOST: f32 = 100.0;
    const NORMAL_LOSS: f32 = 12.5;

    fn grounded() -> Support {
        Support {
            most: MOST,
            is_grounded: true,
            ..Default::default()
        }
    }

    fn on(single: &[(usize, f32)]) -> Support {
        Support {
            most: MOST,
            single: single.to_vec(),
            ..Default::default()
        }
    }

    #[test]
    fn structures_match_the_game() {
        assert_eq!(size_of::<Supporter>(), 0x20);
    }

    #[test]
    fn stability_falls_with_the_distance() {
        let row = [
            on(&[(1, 50.0)]),
            on(&[(0, 50.0), (2, 50.0)]),
            on(&[(1, 50.0), (3, 40.0)]),
            grounded(),
        ];
        assert_eq!(integrities(&row), [0.0, 10.0, 60.0, 100.0]);
    }

    #[test]
    fn stability_has_a_limit() {
        let weak = Support {
            most: 30.0,
            ..on(&[(0, 10.0)])
        };
        assert_eq!(integrities(&[grounded(), weak]), [100.0, 30.0]);
    }

    #[test]
    fn buildings_do_not_hold_each_other() {
        let pair = [on(&[(1, 0.0)]), on(&[(0, 0.0)])];
        assert_eq!(integrities(&pair), [0.0, 0.0]);
    }

    #[test]
    fn two_sides_carry_more() {
        let bridge = Support {
            single: vec![(0, 90.0), (1, 90.0)],
            pairs: vec![[(0, 20.0), (1, 40.0)]],
            ..on(&[])
        };
        let values = integrities(&[grounded(), grounded(), bridge]);
        assert_eq!(values[2], 70.0);
    }

    #[test]
    fn losses_depend_on_the_direction() {
        let losses = Losses {
            above: 2.0,
            below: 1.0,
            horizontal: 3.0,
        };
        let center = [0.0, 0.0, 100.0];
        assert_eq!(losses.between(center, [0.0, 0.0, 300.0]), (4.0, 6.0));
        assert_eq!(losses.between(center, [0.0, 0.0, 0.0]), (1.0, 3.0));
        assert_eq!(losses.between(center, center), (0.25, 0.75));
    }

    /// Needs the running game with a loaded save. Only reads.
    #[test]
    #[ignore = "needs the running game"]
    fn calculates_like_the_running_game() {
        let game = Game::find_running();
        let engine = game.engine();
        let [settings, component] = engine
            .find_objects([
                "Default__StructuralIntegritySettings",
                "Default__ConstructIntegrityComponent",
            ])
            .unwrap();
        let stability = Stability::find(engine, settings).unwrap();
        let read_f32 = |place: usize| engine.memory.read::<f32>(place).unwrap();
        let components: Vec<usize> = engine
            .instances_of(component)
            .into_iter()
            .filter(|&it| read_f32(it + INTEGRITY) > 0.0 || read_f32(it + CENTER) != 0.0)
            .collect();
        let stored = stability.read(engine, &components, None).unwrap();
        let grounded = stored.iter().filter(|it| it.is_grounded).count();
        println!("{} buildings, {grounded} on the ground", components.len());
        assert!(grounded > 0);
        for (value, component) in integrities(&stored).into_iter().zip(&components) {
            let real = read_f32(component + INTEGRITY);
            assert!((value - real).abs() < 0.1, "{value} instead of {real}");
        }
        const OWNER: usize = 0x20;
        let buildings = Buildings::find(engine).unwrap();
        let owners: Vec<usize> = components
            .iter()
            .map(|component| engine.pointer(component + OWNER).unwrap())
            .collect();
        let found = buildings.of_kind(engine, &owners, SUPPORTED);
        let found: Vec<usize> = found
            .into_iter()
            .filter_map(|(_, [place])| engine.pointer(place))
            .collect();
        assert_eq!(found, components);
        let class = engine.class_of(settings).unwrap();
        let loss = engine.property(class, "BaseIntegrityLossPerMeter").unwrap();
        println!("loss per meter: {}", read_f32(settings + loss));
        for loss in [6.0, NORMAL_LOSS, 25.0, 50.0] {
            let falling = stability.falling(engine, &components, loss);
            println!("fall with {loss}: {falling:?}");
        }
    }
}
