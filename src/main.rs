use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use deep_belt::{
    content::{Content, Sources},
    equipment::STANDARD_GRAVITY,
    flight::{FlightError, Goal},
    game::{self, Fact, Game},
    navigation::transfer,
    robot::RobotNews,
    system::norm,
    texts,
};
use simwright::{
    engine::SimTime,
    localization::{Translations, requested_language},
};

// Les textes de l'aide viennent de `locales/`, clés `help.<nom du champ>`.
#[derive(Parser)]
#[command(version, subcommand_negates_reqs = true, disable_help_subcommand = true)]
struct Arguments {
    #[command(subcommand)]
    action: Option<Action>,
    #[arg(value_name = "KM", required = true)]
    distance: Option<f64>,
    #[arg(long, visible_alias = "gravite", value_name = "G", default_value_t = 0.1)]
    gravity: f64,
    #[arg(long, value_name = "CODE", global = true)]
    lang: Option<String>,
}

#[derive(Subcommand)]
enum Action {
    Validate {
        #[arg(value_name = "DIR", default_value = "content")]
        content: PathBuf,
    },
    Fly {
        #[arg(value_name = "ID")]
        target: String,
        #[arg(long, value_enum, default_value_t = Aim::Time)]
        goal: Aim,
        #[arg(long, value_name = "H", default_value_t = 48.0)]
        within: f64,
        #[arg(long)]
        orbit: bool,
        #[arg(long, value_name = "ID")]
        mine: Option<String>,
        #[arg(long, value_name = "ID", default_value = "space:first_trip")]
        scenario: String,
        #[arg(long, value_name = "DIR", default_value = "content")]
        content: PathBuf,
    },
}

/// Objectif du calcul automatique.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Aim {
    Time,
    Propellant,
    Cost,
    Comfort,
}

/// Remplace les textes de l'aide par ceux de la langue choisie.
fn localized(command: clap::Command, about: &str, say: &dyn Fn(&str) -> String) -> clap::Command {
    let commands = if command.has_subcommands() {
        format!("{}\n{{subcommands}}\n\n", say("help.commands"))
    } else {
        String::new()
    };
    let template = format!(
        "{{about}}\n\n{} {{usage}}\n\n{commands}{}\n{{positionals}}\n\n{}\n{{options}}",
        say("help.usage"),
        say("help.arguments"),
        say("help.options")
    );
    command
        .mut_subcommands(|command| {
            let about = format!("help.{}", command.get_name());
            localized(command, &about, say)
        })
        .about(say(about))
        .help_template(template)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(Arg::new("help").short('h').long("help").action(ArgAction::Help))
        .mut_args(|argument| {
            let key = format!("help.{}", argument.get_id());
            argument.help(say(&key))
        })
}

/// Lit un dossier de contenus. En cas d'échec, affiche les erreurs.
fn load(root: &Path, texts: &Translations, language: &str) -> Option<Content> {
    let sources = match Sources::read(root) {
        Ok(sources) => sources,
        Err((path, cause)) => {
            let arguments: [(&str, &dyn std::fmt::Display); 2] = [("path", &path), ("cause", &cause)];
            eprintln!("{}", texts.text(language, "content.unreadable", &arguments));
            return None;
        }
    };
    match Content::load(&sources) {
        Ok(content) => Some(content),
        Err(errors) => {
            eprintln!("{}", texts.text(language, "content.invalid", &[]));
            for error in errors {
                eprintln!("{}", texts::diagnostic(texts, language, &error));
            }
            None
        }
    }
}

/// Mène un vol complet et en affiche les étapes.
fn fly(
    content: &Content,
    scenario: &str,
    target: &str,
    (aim, within, orbit): (Aim, f64, bool),
    mine: Option<&str>,
    texts: &Translations,
    language: &str,
) -> Result<(), FlightError> {
    let name = |key: &str| texts.text(language, key, &[]);
    let hours = |date: SimTime| format!("{:.2}", game::seconds(date) / 3600.0);
    let scenario = content.scenario(scenario).ok_or(FlightError::UnknownBody)?;
    let mut game = Game::new(content, scenario)?;
    let longest = within * 3600.0;
    let goal = match aim {
        Aim::Time => Goal::Time,
        Aim::Propellant => Goal::Propellant { longest },
        Aim::Cost => Goal::Cost(game.prices()),
        Aim::Comfort => Goal::Comfort { longest },
    };
    let (_, plan) = game.automatic(target, goal)?;
    plan.check()?;
    let (from, to) = (name(&scenario.station), name(target));
    let distance = format!("{:.0}", plan.distance_m() / 1000.0);
    println!(
        "{}",
        texts.text(
            language,
            "fly.plan",
            &[
                ("from", &from),
                ("to", &to),
                ("hours", &hours(plan.arrival)),
                ("distance", &distance),
                ("mass", &game.mass_kg())
            ]
        )
    );
    let left = game.propellant_kg() - plan.total_kg();
    let peak = format!("{:.3}", plan.peak() / STANDARD_GRAVITY);
    let cost = format!("{:.0}", plan.cost(game.prices()));
    println!(
        "{}",
        texts.text(
            language,
            "fly.propellant",
            &[
                ("used", &plan.total_kg()),
                ("left", &left),
                ("peak", &peak),
                ("cost", &cost)
            ]
        )
    );
    let arrival = plan.arrival;
    let speed = format!("{:.2}", plan.top_speed() / 1000.0);
    game.depart(plan)?;
    for (date, fact) in game.advance_to(arrival)? {
        let date = hours(date);
        let line = match &fact {
            Fact::Cutoff => texts.text(language, "fly.cutoff", &[("hours", &date), ("speed", &speed)]),
            Fact::Ignition => texts.text(language, "fly.ignition", &[("hours", &date), ("speed", &speed)]),
            Fact::Arrived(place) => texts.text(
                language,
                "fly.arrived",
                &[("hours", &date), ("place", &name(place))],
            ),
            Fact::Robot(news) => name(news.key()),
            Fact::Orbiting(place) => texts.text(
                language,
                "fly.orbiting",
                &[("hours", &date), ("place", &name(place))],
            ),
        };
        println!("{line}");
    }
    if orbit {
        let before = game.propellant_kg();
        game.orbit()?;
        let period = game.orbit_period().unwrap_or_default();
        let state = game.ship_state()?.1;
        let distance = format!("{:.0}", norm(state.position));
        let speed = format!("{:.2}", norm(state.velocity));
        game.advance_to(SimTime(game.now().0 + (period * 1e9) as u64))?;
        println!(
            "{}",
            texts.text(
                language,
                "fly.orbit",
                &[
                    ("hours", &hours(game.now())),
                    ("place", &to),
                    ("distance", &distance),
                    ("speed", &speed),
                    ("period", &format!("{:.2}", period / 3600.0)),
                    ("used", &(before - game.propellant_kg())),
                ]
            )
        );
    }
    mine.map_or(Ok(()), |material| mining(&mut game, material, texts, language))
}

/// Remplit la soute avec un matériau. Un robot en panne est réparé aussitôt.
fn mining(
    game: &mut Game<'_>,
    material: &str,
    texts: &Translations,
    language: &str,
) -> Result<(), FlightError> {
    let hours = |date: SimTime| format!("{:.2}", game::seconds(date) / 3600.0);
    let before = game.hold().loaded_kg(game.stores());
    game.mine(material)?;
    let mut done = false;
    while !done {
        let facts = game.advance_to(SimTime(game.now().0 + 3_600_000_000_000))?;
        for (date, fact) in facts {
            let Fact::Robot(news) = fact else { continue };
            match news {
                RobotNews::Broken => game.service_robot(game.now())?,
                RobotNews::Serviced => {}
                RobotNews::Back | RobotNews::HoldFull | RobotNews::Exhausted | RobotNews::NoParts => {
                    done = true
                }
            }
            let loaded = game.hold().loaded_kg(game.stores());
            let news = texts.text(language, news.key(), &[]);
            println!(
                "{}",
                texts.text(
                    language,
                    "fly.robot",
                    &[("hours", &hours(date)), ("news", &news), ("loaded", &loaded)]
                )
            );
        }
    }
    let loaded = game.hold().loaded_kg(game.stores()) - before;
    println!(
        "{}",
        texts.text(
            language,
            "fly.mined",
            &[("loaded", &loaded), ("left", &game.propellant_kg())]
        )
    );
    Ok(())
}

/// Vérifie un dossier de contenus et le résume.
fn validate(content: &Content, texts: &Translations, language: &str) {
    let names: Vec<String> = content
        .materials()
        .map(|material| texts.text(language, &material.key, &[]))
        .collect();
    let names = names.join(", ");
    println!(
        "{}",
        texts.text(language, "content.materials", &[("names", &names)])
    );
    for ship in content.ships() {
        let name = texts.text(language, &ship.key, &[]);
        let capacity = ship.cargo_capacity.milligrams() / 1_000_000;
        println!(
            "{}",
            texts.text(
                language,
                "content.ship",
                &[("name", &name), ("capacity", &capacity)]
            )
        );
    }
    for scenario in content.scenarios() {
        let name = texts.text(language, &scenario.key, &[]);
        let ship = texts.text(language, &scenario.ship, &[]);
        println!(
            "{}",
            texts.text(language, "content.scenario", &[("name", &name), ("ship", &ship)])
        );
    }
}

fn main() -> ExitCode {
    let texts = match texts::load() {
        Ok(texts) => texts,
        Err(error) => {
            eprintln!("locales: {error}");
            return ExitCode::FAILURE;
        }
    };
    let request = requested_language(std::env::args(), |name| std::env::var(name).ok());
    let language = texts.choose(&request);
    let command = Arguments::command().disable_version_flag(true).arg(
        Arg::new("version")
            .short('V')
            .long("version")
            .action(ArgAction::Version),
    );
    let matches = localized(command, "help.about", &|key| texts.text(language, key, &[])).get_matches();
    let args = Arguments::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
    if let Some(action) = args.action {
        let (Action::Validate { content: root } | Action::Fly { content: root, .. }) = &action;
        let Some(content) = load(root, &texts, language) else {
            return ExitCode::FAILURE;
        };
        let Action::Fly {
            target,
            scenario,
            goal,
            within,
            orbit,
            mine,
            ..
        } = action
        else {
            validate(&content, &texts, language);
            return ExitCode::SUCCESS;
        };
        if content.scenario(&scenario).is_none() {
            eprintln!("{}", texts.text(language, "fly.unknown", &[("name", &scenario)]));
            return ExitCode::FAILURE;
        }
        return match fly(
            &content,
            &scenario,
            &target,
            (goal, within, orbit),
            mine.as_deref(),
            &texts,
            language,
        ) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{}", texts.text(language, error.key(), &[]));
                ExitCode::FAILURE
            }
        };
    }
    // `clap` exige la distance quand il n'y a pas de sous-commande.
    match transfer(
        args.distance.unwrap_or_default() * 1000.0,
        args.gravity * STANDARD_GRAVITY,
    ) {
        Ok((seconds, peak)) => {
            let hours = format!("{:.2}", seconds / 3600.0);
            let speed = format!("{:.2}", peak / 1000.0);
            println!(
                "{}",
                texts.text(language, "flight.result", &[("hours", &hours), ("speed", &speed)])
            );
            ExitCode::SUCCESS
        }
        Err(_) => {
            eprintln!("{}", texts.text(language, "flight.invalid", &[]));
            ExitCode::FAILURE
        }
    }
}
