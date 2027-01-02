//! Panneaux de texte et boutons. Un clic fait la même chose que la touche correspondante.

use bevy::{input::keyboard::Key, picking::hover::Hovered, prelude::*, ui::Pressed, ui_widgets::Button};

use crate::{PANE, Session, View, destinations, planning, short_help, shown, text};

/// Ce que fait un bouton.
#[derive(Component, Debug, Clone, PartialEq)]
pub enum Act {
    /// Appuie sur une touche tant que le bouton est tenu.
    Key(Key),
    /// Choisit un lieu, par son rang.
    Stop(usize),
    /// Choisit un réglage du calculateur.
    Row(usize),
    /// Change un réglage, vers l'avant ou vers l'arrière.
    Change(usize, bool),
}

/// Morceau d'une ligne.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub text: String,
    pub act: Option<Act>,
    /// Mis en valeur : c'est le choix actuel.
    pub lit: bool,
}

impl Cell {
    pub fn button(text: String, act: Act, lit: bool) -> Self {
        Self {
            text,
            act: Some(act),
            lit,
        }
    }
}

impl From<String> for Cell {
    fn from(text: String) -> Self {
        Self {
            text,
            act: None,
            lit: false,
        }
    }
}

pub type Line = Vec<Cell>;

/// Lignes de simple texte.
pub fn plain(lines: impl IntoIterator<Item = String>) -> Vec<Line> {
    lines.into_iter().map(|line| vec![line.into()]).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    /// Réglages du calculateur, à gauche.
    Settings,
    /// Destinations ou aide, à droite.
    Side,
    /// Touches utiles, en bas.
    Keys,
}

#[derive(Component)]
pub struct Pane {
    spot: Spot,
    lines: Vec<Line>,
}

/// Texte d'un panneau : sa ligne et son rang dans la ligne.
#[derive(Component)]
pub struct Slot(Entity, usize, usize);

pub fn build(commands: &mut Commands) {
    let (near, auto) = (px(12), Val::Auto);
    for (spot, left, right, top, bottom) in [
        (Spot::Settings, near, auto, near, auto),
        (Spot::Side, auto, near, near, auto),
        (Spot::Keys, near, near, auto, near),
    ] {
        commands.spawn((
            Pane {
                spot,
                lines: Vec::new(),
            },
            Node {
                position_type: PositionType::Absolute,
                left,
                right,
                top,
                bottom,
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(px(10)),
                row_gap: px(1),
                ..default()
            },
            BackgroundColor(PANE),
            Visibility::Hidden,
        ));
    }
}

const TEXT: Color = Color::srgb(0.75, 0.92, 1.0);
const LIT: Color = Color::srgb(1.0, 0.85, 0.4);
const BUTTON: Color = Color::srgba(0.12, 0.26, 0.38, 0.85);
const HOVER: Color = Color::srgb(0.2, 0.42, 0.58);

/// Deux panneaux de même forme gardent leurs boutons : un clic en cours n'est pas perdu.
fn same_shape(old: &[Line], new: &[Line]) -> bool {
    let acts = |lines: &[Line]| -> Vec<Vec<(Option<Act>, bool)>> {
        let line = |line: &Line| line.iter().map(|cell| (cell.act.clone(), cell.lit)).collect();
        lines.iter().map(line).collect()
    };
    acts(old) == acts(new)
}

/// Met à jour le contenu des panneaux.
pub fn fill(
    session: Res<Session>,
    mut commands: Commands,
    mut panes: Query<(Entity, &mut Pane, &mut Visibility)>,
    mut slots: Query<(&Slot, &mut Text)>,
) {
    let computer = session.view == View::Computer;
    for (entity, mut pane, mut visibility) in &mut panes {
        let lines = match pane.spot {
            Spot::Settings if computer => planning(&session),
            Spot::Side if session.help => {
                let key = if computer {
                    "computer.help_all"
                } else {
                    "client.help_all"
                };
                plain([session.say(key, &[])])
            }
            Spot::Side if computer => destinations(&session),
            Spot::Keys => vec![short_help(&session)],
            _ => Vec::new(),
        };
        visibility.set_if_neq(shown(!lines.is_empty()));
        if lines == pane.lines {
            continue;
        }
        if same_shape(&pane.lines, &lines) {
            for (slot, mut text) in slots.iter_mut().filter(|(slot, _)| slot.0 == entity) {
                text.set_if_neq(Text(lines[slot.1][slot.2].text.clone()));
            }
        } else {
            let size = if pane.spot == Spot::Settings { 16.0 } else { 15.0 };
            commands
                .entity(entity)
                .despawn_children()
                .with_children(|parent| spawn(parent, entity, &lines, size));
        }
        pane.lines = lines;
    }
}

fn spawn(parent: &mut ChildSpawnerCommands, pane: Entity, lines: &[Line], size: f32) {
    for (row, line) in lines.iter().enumerate() {
        let node = Node {
            column_gap: px(6),
            row_gap: px(4),
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            ..default()
        };
        parent.spawn(node).with_children(|parent| {
            for (rank, cell) in line.iter().enumerate() {
                let colour = if cell.lit { LIT } else { TEXT };
                let words = (Slot(pane, row, rank), text(size, colour));
                let fill = |mut commands: EntityCommands<'_>| {
                    commands.insert(Text(cell.text.clone()));
                };
                if let Some(act) = &cell.act {
                    let node = Node {
                        padding: UiRect::axes(px(7), px(1)),
                        border_radius: BorderRadius::all(px(4)),
                        ..default()
                    };
                    parent
                        .spawn((
                            Button,
                            Hovered::default(),
                            act.clone(),
                            node,
                            BackgroundColor(BUTTON),
                        ))
                        .with_children(|parent| fill(parent.spawn(words)));
                } else {
                    fill(parent.spawn(words));
                }
            }
        });
    }
}

/// Éclaire le bouton sous la souris.
pub fn hover(
    mut buttons: Query<(&Hovered, &mut BackgroundColor), (Changed<Hovered>, With<Act>, Without<NamePlate>)>,
) {
    for (hovered, mut colour) in &mut buttons {
        colour.0 = if hovered.get() { HOVER } else { BUTTON };
    }
}

/// Nom d'un lieu dans la scène : cliquable, mais sans fond.
#[derive(Component)]
pub struct NamePlate;

/// Transmet les clics : touches, lieux et réglages.
pub fn press(
    buttons: Query<&Act, With<Pressed>>,
    mut keys: ResMut<ButtonInput<Key>>,
    mut session: ResMut<Session>,
    mut down: Local<Option<Act>>,
) {
    let current = buttons.iter().next().cloned();
    if current == *down {
        return;
    }
    // Un bouton relâché, ou disparu, relâche toujours sa touche.
    if let Some(Act::Key(key)) = down.take() {
        keys.release(key);
    }
    if let Some(act) = &current {
        act_on(act, &mut keys, &mut session);
    }
    *down = current;
}

fn act_on(act: &Act, keys: &mut ButtonInput<Key>, session: &mut Session) {
    let computer = session.view == View::Computer;
    match act {
        Act::Key(key) => keys.press(key.clone()),
        Act::Stop(place) if computer => session.pick(*place),
        Act::Row(row) if computer => session.computer.row = *row,
        Act::Change(row, forward) if computer => {
            session.computer.row = *row;
            session.change_setting(*forward);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::french;

    fn world() -> App {
        let mut app = App::new();
        app.insert_resource(french())
            .init_resource::<ButtonInput<Key>>()
            .add_systems(Update, press);
        app
    }

    /// Tenir le bouton tient la touche, et le perdre la relâche.
    #[test]
    fn a_button_holds_its_key() {
        let mut app = world();
        let button = app.world_mut().spawn((Pressed, Act::Key(Key::Enter))).id();
        app.update();
        app.update();
        assert!(app.world().resource::<ButtonInput<Key>>().pressed(Key::Enter));
        app.world_mut().entity_mut(button).despawn();
        app.update();
        assert!(!app.world().resource::<ButtonInput<Key>>().pressed(Key::Enter));
    }

    #[test]
    fn a_click_chooses_a_place_only_in_the_computer() {
        let mut app = world();
        let before = app.world().resource::<Session>().target;
        let other = app.world().resource::<Session>().game.system().bodies.len() - 1;
        assert_ne!(before, other);
        let button = app.world_mut().spawn((Pressed, Act::Stop(other))).id();
        app.update();
        assert_eq!(app.world().resource::<Session>().target, before);
        app.world_mut().entity_mut(button).remove::<Pressed>();
        app.update();
        app.world_mut().resource_mut::<Session>().open_computer();
        app.world_mut().entity_mut(button).insert(Pressed);
        app.update();
        assert_eq!(app.world().resource::<Session>().target, other);
    }

    /// Chaque texte affiché existe dans les fichiers de langue.
    #[test]
    fn no_text_is_missing() {
        let mut session = french();
        let mut all: Vec<Line> = vec![short_help(&session)];
        session.open_computer();
        for _ in 0..session.computer.stops.len() {
            session.next_stop(true);
            all.extend(planning(&session));
            all.extend(destinations(&session));
        }
        all.push(short_help(&session));
        session.load();
        all.push(short_help(&session));
        session.hold_departure(true, 2.0);
        all.push(short_help(&session));
        session.open_computer();
        session.next_stop(true);
        all.extend(planning(&session));
        for cell in all.iter().flatten() {
            for start in ["computer.", "client.", "space:"] {
                assert!(!cell.text.contains(start), "{}", cell.text);
            }
        }
    }
}
