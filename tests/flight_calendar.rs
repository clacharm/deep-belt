//! Validation du calendrier de vol avec le moteur Simwright.

use std::time::Duration;

use deep_belt::navigation::transfer;
use simwright::engine::{Engine, Event, SimDuration, SimTime, SystemId};

#[test]
fn flight_events_are_independent_of_display_updates() {
    let (seconds, _) = transfer(100_000_000.0, 0.980665).unwrap();
    let nanos = u64::try_from(Duration::from_secs_f64(seconds / 2.0).as_nanos()).unwrap();
    let half = SimDuration::from_nanos(nanos).unwrap();
    let ship = SystemId(1);

    for updates in [1, 60] {
        let mut engine = Engine::new(half);
        engine.register(ship, half).unwrap();
        let mut events = Vec::new();
        for frame in 1..=updates {
            let time = SimTime(2 * nanos * frame / updates);
            engine
                .run_until(time, |date, event| events.push((date, event)))
                .unwrap();
        }
        assert_eq!(
            events,
            [
                (SimTime(nanos), Event::Tick(ship)),
                (SimTime(2 * nanos), Event::Tick(ship))
            ]
        );
    }
}
