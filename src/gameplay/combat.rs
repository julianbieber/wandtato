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

/// When a point that moves straight `from` one place `to` another first comes within
/// `reach` of the origin, as the part of its way it has then covered. Zero if it starts
/// there, `None` if it never comes that close.
pub fn first_within(reach: f32, from: Vec2, to: Vec2) -> Option<f32> {
    let outside = from.length_squared() - reach * reach;
    if outside <= 0.0 {
        return Some(0.0);
    }
    let way = to - from;
    let approach = -from.dot(way);
    let discriminant = approach * approach - way.length_squared() * outside;
    if approach <= 0.0 || discriminant < 0.0 {
        return None;
    }
    let part = outside / (approach + discriminant.sqrt());
    (part <= 1.0).then_some(part)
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
    fn a_point_that_passes_through_is_within_reach_from_the_near_side_on() {
        let from = Vec2::new(-10.0, 3.0);
        let part = first_within(5.0, from, Vec2::new(10.0, 3.0)).unwrap();
        assert!((part - 0.3).abs() < 1e-5);
    }

    #[test]
    fn a_point_that_starts_within_reach_is_there_at_once() {
        let inside = Vec2::new(1.0, 0.0);
        assert_eq!(first_within(5.0, inside, inside), Some(0.0));
        assert_eq!(first_within(5.0, inside, 20.0 * inside), Some(0.0));
    }

    #[test]
    fn a_point_that_stops_short_passes_by_or_moves_away_never_comes_within_reach() {
        let from = Vec2::new(-10.0, 0.0);
        for to in [
            from,
            Vec2::new(-6.0, 0.0),
            Vec2::new(-20.0, 0.0),
            Vec2::new(10.0, 20.0),
        ] {
            assert_eq!(first_within(5.0, from, to), None, "{to}");
        }
    }

    #[test]
    fn bodies_touch_when_their_edges_meet() {
        let at = |x| Transform::from_xyz(x, 0.0, 0.0);
        assert!(touching(&at(0.0), Radius(3.0), &at(5.0), Radius(2.0)));
        assert!(!touching(&at(0.0), Radius(3.0), &at(5.1), Radius(2.0)));
    }
}
