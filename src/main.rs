use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand};
use deep_belt::{
    content::{Content, Sources},
    navigation::transfer,
    texts,
};
use simwright::localization::{Translations, requested_language};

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

/// Vérifie un dossier de contenus et le résume.
fn validate(root: &Path, texts: &Translations, language: &str) -> ExitCode {
    let sources = match Sources::read(root) {
        Ok(sources) => sources,
        Err((path, cause)) => {
            let arguments: [(&str, &dyn std::fmt::Display); 2] = [("path", &path), ("cause", &cause)];
            eprintln!("{}", texts.text(language, "content.unreadable", &arguments));
            return ExitCode::FAILURE;
        }
    };
    let content = match Content::load(&sources) {
        Ok(content) => content,
        Err(errors) => {
            eprintln!("{}", texts.text(language, "content.invalid", &[]));
            for error in errors {
                eprintln!("{error}");
            }
            return ExitCode::FAILURE;
        }
    };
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
    ExitCode::SUCCESS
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
    if let Some(Action::Validate { content }) = args.action {
        return validate(&content, &texts, language);
    }
    // `clap` exige la distance quand il n'y a pas de sous-commande.
    match transfer(args.distance.unwrap_or_default() * 1000.0, args.gravity * 9.80665) {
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
