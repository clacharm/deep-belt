# Deep Belt

[![CI](https://github.com/clacharm/deep-belt/actions/workflows/ci.yml/badge.svg)](https://github.com/clacharm/deep-belt/actions/workflows/ci.yml)

You leave a mining station in a salvage ship bought on credit. On board, the drill and the refinery share the same radiators. Back at the dock, the price of ore may have changed since the last message you received. How many tonnes must you bring home to fly again tomorrow?

**Deep Belt** is a space simulation game about prospecting, mining and trading in a moving solar system. The name is provisional.

**Status: early prototype, not playable yet.** The only program is a flight calculator, used to design the game. The first mining mission is specified but not written.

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

## Languages

The program speaks English and French. It follows the language of your system, or the `--lang` option:

```bash
cargo run --locked -- 100000 --lang fr
```

Each language is one simple file in [`locales/`](locales). To add yours, see [how to translate](CONTRIBUTING.md#translate). Some error messages about the command line itself are always in English.

## Code

- [`src/navigation.rs`](src/navigation.rs) computes the flight.
- [`src/lib.rs`](src/lib.rs) exposes the simulation, independent of any display.
- [`src/texts.rs`](src/texts.rs) loads the language files.
- [`src/main.rs`](src/main.rs) is the command-line program.
- [`tests/`](tests/command.rs) checks the compiled program.
- [`integration/moteur/`](integration/moteur/tests/vol.rs) checks flight events against the shared engine.

## Shared engine

Deep Belt will run on [Moteur commun](https://github.com/clacharm/moteur-commun), a simulation engine shared with [Objectif Noël](https://github.com/clacharm/objectif-noel). The game already uses its translation library. The simulation itself is only connected in a separate test package. To run that test, clone the engine next to this project, in a folder named `Moteur_commun`:

```bash
git clone https://github.com/clacharm/moteur-commun.git ../Moteur_commun
cargo test --manifest-path integration/moteur/Cargo.toml --locked
```

## Design documents

They are in French:

- [World, factions and careers](docs/specs/univers.md)
- [First mining trip and success criteria](docs/specs/mission.md)
- [Navigation, ship and heat management](docs/specs/physique.md)
- [Mining, markets, information and exploration](docs/specs/monde.md)
- [Target architecture](docs/architecture/README.md), [engine contract](docs/architecture/moteur.md), [content rules](docs/architecture/contenus.md) and [requests to the engine](docs/architecture/evolutions.md)
- [Quality requirements](docs/exigences.md)

See also the [changelog](CHANGELOG.md) and [how to contribute](CONTRIBUTING.md).

## License

Copyright (C) 2027 Cédric Lacharmoise. Released under [GPL-3.0-or-later](LICENSE).
