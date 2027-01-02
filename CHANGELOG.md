# Changelog

Notable changes to this project. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). No version has been released yet.

## [Unreleased]

### Added

- Five more asteroids in the belt: Lot 12, the Crumb, the Coal Scuttle, the Dirty Snowball and the Anvil, with their own size, density, distance and deposits.
- Flight calculator: duration and top speed of a straight flight with turnaround at mid-course.
- Test of flight events against the shared engine, run with the other tests.
- Specifications of the world, the first mission, physics, mining and markets.
- Target architecture, content rules and requests to the shared engine.
- Checks run locally and in CI: formatting, Clippy, tests, coverage, dependency audit and secret scan.
- English and French texts, one TOML file per language in `locales/`, chosen from the system or with `--lang`.
- English names for the options; the French names still work.
- Contributing guide.
- First content files in `content/`: twelve raw materials and the ship L’Écope. `deep-belt validate` checks them and gives the place of every error.
- First scenario, in `content/scenarios/`: the ship, its cargo and the stocks of the dock at the start. A cargo too heavy for the ship is refused.
- Flight plans in three phases: acceleration, coasting with the engine off, braking. Propellant is counted, and a flight without enough of it is refused.
- Automatic flight plans for the shortest flight, the least propellant, the lowest cost or the gentlest acceleration: `deep-belt fly space:lot_7 --goal propellant --within 24`.
- Engine, tank and crew couches are separate pieces of equipment, each in its own content file.
- First mining robot: it brings ore to the hold trip after trip, recharges on board, wears out and needs service with spare parts. `deep-belt fly space:lot_7 --mine space:iron_ore` fills the hold. Robots are described in `content/robots/`, and places list their deposits.
- Clearer controls: each screen shows its useful keys, and **H** shows them all. Keys, places and settings can be clicked.
- Sheet of each place in the flight computer: size, mass, gravity and share of each material.
- The flight computer draws the orbits, lists the places by distance or flight time, centres its map on the trip, the ship or a place, and plays a simulation. A route is loaded first; leaving then takes a held key, and changing course in flight a longer one.
- Random deliveries at the dock, of goods and of robots for sale. The station uses its stocks, so a full dock buys again later. The same `seed` gives the same game.
- Robots are visible: stowed on the ship, flying, and drilling on the ground of the asteroid. **F** follows one closely.
- Robot fleet: buy more mining robots at the dock, up to the bays of the ship, and give orders to one or to all. `deep-belt fly space:lot_7 --mine space:iron_ore --robots 2` fills the hold faster.
- Trade at the dock: sell the cargo, buy propellant, spare parts and materials, pay the engine overhaul and the first instalment of the debt. The first mission can be won or lost. `deep-belt fly space:lot_7 --goal cost --mine space:iron_ore --home` plays it from dock to dock.
- Refuelling at the dock.
- Autopilot near a place: hold position against its gravity, orbit with the engine off, or move to another distance. `deep-belt fly space:lot_7 --orbit` flies one full turn. Places now have a density.
- 3D window, made with Bevy in the separate package `client/`: outside view, cockpit and flight computer.
- Flight computer: choose the destination, the goal, the thrust and the coasting time, and see the trip between the two orbits with the meeting point.
- Piloted flight to a moving place, with a change of course in flight. `deep-belt fly space:lot_7` flies it in the terminal.
- First star system, in `content/systems/`: the station Sillage and the asteroid Lot 7, each on its orbit.
- Cargo hold shared by all materials. Its capacity is read from the ship file, so it changes without recompiling.
- GPL-3.0-or-later license.

### Changed

- The shared engine is updated. It now limits the room of the hold itself, and every request made during a game is recorded and can be replayed.
- Errors in content files are shown in the chosen language.
- README and changelog are now in English. The design documents stay in French.
