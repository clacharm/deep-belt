use std::collections::BTreeSet;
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
        #[arg(long, value_name = "N", default_value_t = 1)]
        robots: usize,
        #[arg(long)]
        home: bool,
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

/// Partie jouée depuis le terminal, et la langue de ses textes.
struct Trip<'a> {
    game: Game<'a>,
    texts: &'a Translations,
    language: &'a str,
}

/// Mène une sortie et en affiche les étapes.
fn fly(
    content: &Content,
    scenario: &str,
    target: &str,
    (aim, within, orbit): (Aim, f64, bool),
    (mine, robots, home): (Option<&str>, usize, bool),
    texts: &Translations,
    language: &str,
) -> Result<(), FlightError> {
    let scenario = content.scenario(scenario).ok_or(FlightError::UnknownBody)?;
    let game = Game::new(content, scenario)?;
    let longest = within * 3600.0;
    let goal = match aim {
        Aim::Time => Goal::Time,
        Aim::Propellant => Goal::Propellant { longest },
        Aim::Cost => Goal::Cost(game.prices()),
        Aim::Comfort => Goal::Comfort { longest },
    };
    let mut trip = Trip {
        game,
        texts,
        language,
    };
    trip.hire(robots)?;
    trip.travel(&scenario.station, target, goal)?;
    if orbit {
        trip.orbit(target)?;
    }
    if let Some(material) = mine {
        trip.mine(material)?;
    }
    if home {
        trip.travel(target, &scenario.station, goal)?;
        trip.trade()?;
    }
    Ok(())
}

impl Trip<'_> {
    fn say(&self, key: &str, arguments: &[(&str, &dyn std::fmt::Display)]) -> String {
        self.texts.text(self.language, key, arguments)
    }

    /// Affiche ce qui est arrivé, avec l'heure.
    fn report(&self, facts: &[(SimTime, Fact)], speed: &str) {
        for (date, fact) in facts {
            let hours = hours(*date);
            let event = |key| self.say(key, &[("hours", &hours), ("speed", &speed)]);
            let at = |key, place: &str| {
                let place = self.say(place, &[]);
                self.say(key, &[("hours", &hours), ("place", &place)])
            };
            let line = match fact {
                Fact::Cutoff => event("fly.cutoff"),
                Fact::Ignition => event("fly.ignition"),
                Fact::Paid => event("fly.paid"),
                Fact::Missed => event("fly.missed"),
                Fact::Delivered(material, mass) => {
                    let name = self.say(material, &[]);
                    let arguments: [(&str, &dyn std::fmt::Display); 3] =
                        [("hours", &hours), ("mass", mass), ("material", &name)];
                    self.say("fly.delivered", &arguments)
                }
                Fact::RobotForSale(model) => {
                    let name = self.say(model, &[]);
                    self.say("fly.robot_for_sale", &[("hours", &hours), ("robot", &name)])
                }
                Fact::Arrived(place) => at("fly.arrived", place),
                Fact::Orbiting(place) => at("fly.orbiting", place),
                Fact::Robot(robot, news) => {
                    let loaded = self.game.hold().loaded_kg(self.game.stores());
                    let news = self.say(news.key(), &[]);
                    let arguments: [(&str, &dyn std::fmt::Display); 4] = [
                        ("hours", &hours),
                        ("robot", &(robot + 1)),
                        ("news", &news),
                        ("loaded", &loaded),
                    ];
                    self.say("fly.robot", &arguments)
                }
            };
            println!("{line}");
        }
    }

    /// Achète les robots les moins chers du quai, jusqu'à en avoir ce nombre.
    fn hire(&mut self, robots: usize) -> Result<(), FlightError> {
        while self.game.robots().len() < robots {
            let offers = self.game.offers().iter().enumerate();
            let cheapest = offers.min_by_key(|(_, offer)| offer.credits);
            let (index, offer) = cheapest.ok_or(FlightError::UnknownRobot)?;
            let name = self.say(&offer.robot.model.key, &[]);
            let credits = self.game.buy_robot(index)?;
            println!(
                "{}",
                self.say("fly.hired", &[("robot", &name), ("credits", &credits)])
            );
        }
        Ok(())
    }

    /// Mène un vol complet.
    fn travel(&mut self, from: &str, target: &str, goal: Goal) -> Result<(), FlightError> {
        let (_, plan) = self.game.automatic(target, goal)?;
        plan.check()?;
        let (from, to) = (self.say(from, &[]), self.say(target, &[]));
        let distance = format!("{:.0}", plan.distance_m() / 1000.0);
        let duration = format!("{:.2}", plan.duration() / 3600.0);
        println!(
            "{}",
            self.say(
                "fly.plan",
                &[
                    ("from", &from),
                    ("to", &to),
                    ("hours", &duration),
                    ("distance", &distance),
                    ("mass", &self.game.mass_kg())
                ]
            )
        );
        let left = self.game.propellant_kg() - plan.total_kg();
        let peak = format!("{:.3}", plan.peak() / STANDARD_GRAVITY);
        let cost = format!("{:.0}", plan.cost(self.game.prices()));
        println!(
            "{}",
            self.say(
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
        self.game.depart(plan)?;
        let facts = self.game.advance_to(arrival)?;
        self.report(&facts, &speed);
        Ok(())
    }

    /// Fait un tour complet autour du lieu.
    fn orbit(&mut self, target: &str) -> Result<(), FlightError> {
        let before = self.game.propellant_kg();
        self.game.orbit()?;
        let period = self.game.orbit_period().unwrap_or_default();
        let state = self.game.ship_state()?.1;
        let distance = format!("{:.0}", norm(state.position));
        let speed = format!("{:.2}", norm(state.velocity));
        let end = SimTime(self.game.now().0 + (period * 1e9) as u64);
        let facts = self.game.advance_to(end)?;
        self.report(&facts, "");
        println!(
            "{}",
            self.say(
                "fly.orbit",
                &[
                    ("hours", &hours(self.game.now())),
                    ("place", &self.say(target, &[])),
                    ("distance", &distance),
                    ("speed", &speed),
                    ("period", &format!("{:.2}", period / 3600.0)),
                    ("used", &(before - self.game.propellant_kg())),
                ]
            )
        );
        Ok(())
    }

    /// Remplit la soute avec un matériau. Un robot en panne est réparé aussitôt.
    fn mine(&mut self, material: &str) -> Result<(), FlightError> {
        let before = self.game.hold().loaded_kg(self.game.stores());
        let mut working: BTreeSet<usize> = (0..self.game.robots().len()).collect();
        for robot in &working {
            self.game.mine(*robot, material)?;
        }
        while !working.is_empty() {
            // Un quart d'heure : la réparation commence peu après la panne.
            let next = SimTime(self.game.now().0 + 900_000_000_000);
            let facts = self.game.advance_to(next)?;
            self.report(&facts, "");
            for (_, fact) in facts {
                let Fact::Robot(robot, news) = fact else { continue };
                match news {
                    RobotNews::Broken => self.game.service_robot(robot, self.game.now())?,
                    RobotNews::Serviced => {}
                    RobotNews::Back | RobotNews::HoldFull | RobotNews::Exhausted | RobotNews::NoParts => {
                        working.remove(&robot);
                    }
                }
            }
        }
        let loaded = self.game.hold().loaded_kg(self.game.stores()) - before;
        let left = self.game.propellant_kg();
        println!(
            "{}",
            self.say("fly.mined", &[("loaded", &loaded), ("left", &left)])
        );
        Ok(())
    }

    /// Vend la cargaison, paie la révision et l'échéance, puis affiche le bilan.
    fn trade(&mut self) -> Result<(), FlightError> {
        // Un refus n'empêche pas la suite : on paie ce qu'on peut, et le bilan s'affiche toujours.
        match self.game.sell_all() {
            Ok(sales) => {
                for sale in sales {
                    let name = self.say(&sale.material, &[]);
                    let arguments: [(&str, &dyn std::fmt::Display); 3] = [
                        ("mass", &sale.mass_kg),
                        ("material", &name),
                        ("credits", &sale.credits),
                    ];
                    println!("{}", self.say("fly.sold", &arguments));
                }
            }
            Err(error @ (FlightError::NothingToSell | FlightError::NoBuyer)) => {
                println!("{}", self.say(error.key(), &[]));
            }
            Err(error) => return Err(error),
        }
        // L'échéance d'abord : elle seule fait perdre la mission.
        for result in [self.game.pay(), self.game.overhaul()] {
            match result {
                Err(error @ (FlightError::NoMoney { .. } | FlightError::Overdue)) => {
                    println!("{}", self.say(error.key(), &[]));
                }
                other => other?,
            }
        }
        let account = self.game.account();
        println!(
            "{}",
            self.say(
                "fly.balance",
                &[("credits", &account.credits()), ("debt", &account.debt())]
            )
        );
        println!(
            "{}",
            self.say(account.outcome().key(), &[("goal", &account.terms().goal)])
        );
        Ok(())
    }
}

fn hours(date: SimTime) -> String {
    format!("{:.2}", game::seconds(date) / 3600.0)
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
            robots,
            home,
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
            (mine.as_deref(), robots, home),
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
