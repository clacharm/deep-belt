//! Vérification du calcul depuis le terminal.

use std::process::Command;

#[test]
fn flight_in_kilometres() {
    let output = Command::new(env!("CARGO_BIN_EXE_deep-belt"))
        .args(["100000", "--gravite", "0.1"])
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
