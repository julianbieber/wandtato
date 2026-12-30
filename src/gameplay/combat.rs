//! Health, and what happens to a body that is hit.

use bevy::prelude::*;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(take_hit);
    }
}

/// How far a round body reaches from its centre.
#[derive(Component, Clone, Copy)]
pub struct Radius(pub f32);

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

impl Health {
    pub fn full(max: f32) -> Self {
        Self { current: max, max }
    }
}

/// Trigger to damage a body. Does nothing to one that has no [`Health`] or has
/// already been killed.
#[derive(EntityEvent)]
pub struct Hit {
    pub entity: Entity,
    pub damage: f32,
}

/// Triggered once on a body whose health reaches zero. The body still exists, with
/// all its components, when observers run.
#[derive(EntityEvent)]
pub struct Killed {
    pub entity: Entity,
}

/// Whether two round bodies touch.
pub fn touching(a: &Transform, a_radius: Radius, b: &Transform, b_radius: Radius) -> bool {
    let reach = a_radius.0 + b_radius.0;
    a.translation
        .truncate()
        .distance_squared(b.translation.truncate())
        <= reach * reach
}

fn take_hit(hit: On<Hit>, mut bodies: Query<&mut Health>, mut commands: Commands) {
    let Ok(mut health) = bodies.get_mut(hit.entity) else {
        return;
    };
    if health.current <= 0.0 {
        return;
    }
    health.current = (health.current - hit.damage).max(0.0);
    if health.current == 0.0 {
        commands.trigger(Killed { entity: hit.entity });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Deaths(u32);

    #[test]
    fn a_body_is_killed_once_however_often_it_is_hit() {
        let mut app = App::new();
        app.add_plugins(CombatPlugin)
            .init_resource::<Deaths>()
            .add_observer(|_: On<Killed>, mut deaths: ResMut<Deaths>| deaths.0 += 1);
        let entity = app.world_mut().spawn(Health::full(10.0)).id();
        for expected in [0, 1, 1] {
            app.world_mut().trigger(Hit {
                entity,
                damage: 6.0,
            });
            app.world_mut().flush();
            assert_eq!(app.world().resource::<Deaths>().0, expected);
        }
        assert_eq!(app.world().get::<Health>(entity).unwrap().current, 0.0);
    }

    #[test]
    fn bodies_touch_when_their_edges_meet() {
        let at = |x| Transform::from_xyz(x, 0.0, 0.0);
        assert!(touching(&at(0.0), Radius(3.0), &at(5.0), Radius(2.0)));
        assert!(!touching(&at(0.0), Radius(3.0), &at(5.1), Radius(2.0)));
    }
}
