//! Vérification du calcul depuis le terminal.
#![allow(clippy::unwrap_used)]

use std::process::Command;

#[test]
fn flight_in_kilometres() {
    let output = Command::new(env!("CARGO_BIN_EXE_deep-belt"))
        .args(["100000", "--gravite", "0.1"])
        .env("LC_ALL", "fr_FR.UTF-8")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        "Durée : 5.61 h | Vitesse maximale : 9.90 km/s\n".as_bytes()
    );
}

#[test]
fn no_thrust() {
    let output = Command::new(env!("CARGO_BIN_EXE_deep-belt"))
        .args(["100000", "--gravite", "0"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

fn run(arguments: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_deep-belt"))
        .args(arguments)
        .env("LC_ALL", "fr_FR.UTF-8")
        .output()
        .unwrap()
}

#[test]
fn option_changes_the_language() {
    for language in ["en", "xx"] {
        let output = run(&["100000", "--gravity", "0.1", "--lang", language]);
        assert_eq!(output.stdout, b"Duration: 5.61 h | Top speed: 9.90 km/s\n");
    }
    let refused = run(&["100000", "--gravity", "0"]);
    assert!(
        String::from_utf8(refused.stderr)
            .unwrap()
            .starts_with("Erreur : ")
    );
}

#[test]
fn help_is_translated() {
    let french = String::from_utf8(run(&["--help"]).stdout).unwrap();
    assert!(french.contains("Utilisation :") && french.contains("Distance en kilomètres"));
    assert!(!french.contains("help."), "{french}");
    let english = String::from_utf8(run(&["--lang=en", "--help"]).stdout).unwrap();
    assert!(english.contains("Usage:") && english.contains("Distance in kilometres"));
}
