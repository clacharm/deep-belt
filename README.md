# Deep Belt

[![CI](https://github.com/clacharm/deep-belt/actions/workflows/ci.yml/badge.svg)](https://github.com/clacharm/deep-belt/actions/workflows/ci.yml)

You leave a mining station in a salvage ship bought on credit. On board, the drill and the refinery share the same radiators. Back at the dock, the price of ore may have changed since the last message you received. How many tonnes must you bring home to fly again tomorrow?

**Deep Belt** is a space simulation game about prospecting, mining and trading in a moving solar system. The name is provisional.

**Status: early prototype.** You can fly between a station and several asteroids in a 3D window, and mine them with a robot. Selling the ore is not written yet.

## Fly the ship

The window needs Rust 1.97.1 or later. The first build takes several minutes, because it compiles [Bevy](https://bevy.org):

```bash
git clone https://github.com/clacharm/deep-belt.git
cd deep-belt
cargo run --locked -p deep-belt-client
```

Press C to open the flight computer, Enter to load the route it shows, then hold Enter to leave the station. The camera follows the ship from behind. Time speeds up during the trip and slows down for the departure and the arrival.

| Key | Action |
|---|---|
| R, T, P | At the dock: refuel, sell the cargo, pay |
| B, N | At the dock: buy the robot, show the next one |
| Enter, held | Leave on the loaded route (1.5 s), or change course in flight (4 s) |
| Space | Pause |
| ↑ ↓ | Speed of time |
| V | Cockpit or outside view |
| C | Flight computer |
| O | Orbit the place, or stop and hold position |
| ← → | Halve or double the distance to the place |
| M | Send the mining robot, or recall it |
| G | Choose the ore |
| E | Service or repair the robot |
| F | Follow a robot |
| 1-9, 0 | Give orders to one robot, or to all |
| Mouse drag | Look around |
| H | Show all the keys |
| Esc | Go back, then quit |

Every key shown on screen is also a button: click it, or hold it, like the key. In the flight computer, click a place or a setting to choose it.

In the flight computer, time stops while you prepare a flight. ↑ ↓ choose a setting and ← → change it. Tab goes through the list of places, sorted by distance or by flight time (D). Space plays a simulation of the flight on the map: nothing is committed. Enter loads the route and takes you back to the cockpit. O changes the view, F centres the map on the trip, the ship or the chosen place, and the mouse wheel zooms.

On a computer with little memory, add `-j 2` to the command. On Linux, install `pkg-config` and `libfontconfig-dev` first.

## Try the flight calculator

You need Rust 1.89 or later. For a flight of 100,000 km at 0.1 g:

```bash
git clone https://github.com/clacharm/deep-belt.git
cd deep-belt
cargo run --locked -- 100000 --gravity 0.1
```

The answer, in English:

```text
Duration: 5.61 h | Top speed: 9.90 km/s
```

This is an ideal straight line: constant acceleration, turnaround at mid-course, constant braking, no gravity.

## Change the content

Materials, engines, tanks, couches, ships and scenarios are text files in [`content/`](content). Change `cargo_capacity_kg` in [`content/ships/ecope.toml`](content/ships/ecope.toml), then check the folder. There is nothing to recompile:

```bash
cargo run --locked -- validate content
```

The command lists the materials, the ships and the scenarios, or gives the file and line of every error. The format is described in the [content rules](docs/architecture/contenus.md), in French.

## Fly without a window

Both the station and the asteroid move. This flies the ship from Sillage to Lot 7:

```bash
cargo run --locked -- fly space:lot_7
```

The ship accelerates, may coast with the engine off, then brakes. By default the flight is the shortest one the tank allows. Choose another goal with `--goal`: `propellant`, `cost` or `comfort`. This one saves propellant and arrives within a day:

```bash
cargo run --locked -- fly space:lot_7 --goal propellant --within 24
```

## Languages

The program speaks English and French. It follows the language of your system, or the `--lang` option:

```bash
cargo run --locked -- 100000 --lang fr
```

Each language is one simple file in [`locales/`](locales). To add yours, see [how to translate](CONTRIBUTING.md#translate). Some error messages about the command line itself are always in English.

## Code

- [`src/navigation.rs`](src/navigation.rs) computes the flight.
- [`src/content.rs`](src/content.rs) reads the materials and the ships.
- [`src/scenario.rs`](src/scenario.rs) reads the scenarios.
- [`src/system.rs`](src/system.rs) moves the stations and asteroids, [`src/flight.rs`](src/flight.rs) plans a flight and [`src/game.rs`](src/game.rs) runs the game.
- [`src/equipment.rs`](src/equipment.rs) reads the engines, tanks and couches.
- [`src/cargo.rs`](src/cargo.rs) holds the cargo of a ship.
- [`src/lib.rs`](src/lib.rs) exposes the simulation, independent of any display.
- [`src/texts.rs`](src/texts.rs) loads the language files.
- [`src/main.rs`](src/main.rs) is the command-line program.
- [`client/`](client/src/main.rs) is the 3D window. It reads the state of the game and sends orders; it holds no rule.
- [`tests/`](tests/command.rs) checks the compiled program.
- [`tests/flight_calendar.rs`](tests/flight_calendar.rs) checks flight events against the shared engine.

## Shared engine

Deep Belt is built on [Simwright](https://github.com/clacharm/simwright), a simulation engine shared with [Objectif Noël](https://github.com/clacharm/objectif-noel). Cargo downloads it at the version set in `Cargo.toml`. Today the game uses its translations, its content catalogue and its stocks, and a test checks flight events with its clock. To work with the engine, read its [user guide](https://github.com/clacharm/simwright/blob/main/docs/USING.md).

## Design documents

They are in French:

- [World, factions and careers](docs/specs/univers.md)
- [First mining trip and success criteria](docs/specs/mission.md)
- [Navigation, ship and heat management](docs/specs/physique.md)
- [Assisted piloting, crew limits, probes and mining robots](docs/specs/pilotage.md)
- [Mining, markets, information and exploration](docs/specs/monde.md)
- [Target architecture](docs/architecture/README.md), [engine contract](docs/architecture/moteur.md), [content rules](docs/architecture/contenus.md) and [requests to the engine](docs/architecture/evolutions.md)
- [Quality requirements](docs/exigences.md)

See also the [changelog](CHANGELOG.md) and [how to contribute](CONTRIBUTING.md).

## License

Copyright (C) 2027 Cédric Lacharmoise. Released under [GPL-3.0-or-later](LICENSE).
