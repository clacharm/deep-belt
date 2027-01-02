//! Soute d'un vaisseau, tenue par les stocks du moteur.
//!
//! Tous les matériaux partagent la même place. Le moteur la compte ici en milligrammes, l'unité exacte des masses.

use std::collections::BTreeMap;

use simwright::{
    content::Measure,
    resources::{InventoryId, Line, Refusal, ResourceId, Stores},
    units::Mass,
};

use crate::content::{Content, Ship};

/// Ressource brûlée par les moteurs.
pub const PROPELLANT: &str = "space:propellant";

/// Ressource usée par l'entretien des robots.
pub const SPARE_PARTS: &str = "space:spare_parts";

const MILLIGRAMS_PER_KG: u64 = 1_000_000;

/// Refus d'un chargement ou d'un déchargement. Rien n'a changé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CargoError {
    #[error("matériau inconnu : {0}")]
    UnknownMaterial(String),
    #[error("vaisseau inconnu : {0}")]
    UnknownShip(String),
    /// La masse n'est pas un nombre entier d'unités de stock.
    #[error("masse non entière dans l'unité de stock")]
    Indivisible,
    /// Place restante, en kilogrammes.
    #[error("soute trop pleine : {free_kg} kg libres")]
    Full { free_kg: u64 },
    #[error("refus des stocks : {0:?}")]
    Stores(Refusal),
}

impl From<Refusal> for CargoError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            // Seule une soute a une place commune, comptée en milligrammes.
            Refusal::NotEnoughSpace { free, .. } => Self::Full {
                free_kg: free / MILLIGRAMS_PER_KG,
            },
            other => Self::Stores(other),
        }
    }
}

/// Un transport prêt à exécuter : ce qui sort d'un stock, et le stock qui le reçoit.
pub type Move = (Line, InventoryId);

/// Soute d'un exemplaire de vaisseau.
#[derive(Debug)]
pub struct Hold {
    inventory: InventoryId,
    /// Matériaux admis, avec la masse d'une unité de stock en milligrammes.
    units: Vec<(ResourceId, u64)>,
}

impl Hold {
    /// Crée une soute qui contient `cargo`, ouverte à tous les matériaux du catalogue.
    ///
    /// # Errors
    /// Refuse un matériau inconnu ou répété, une masse indivisible ou une cargaison trop lourde.
    pub fn new(
        stores: &mut Stores,
        content: &Content,
        ship: &Ship,
        cargo: &[(String, Mass)],
    ) -> Result<Self, CargoError> {
        let inventory = stores.add_inventory()?;
        let mut initial = BTreeMap::new();
        for (key, mass) in cargo {
            let id = material_id(content, key)?;
            if initial.insert(id, amount(content, id, *mass)?).is_some() {
                return Err(Refusal::AlreadyStored(inventory, id).into());
            }
        }
        let mut units = Vec::new();
        for material in content.materials() {
            // Ce qui se compte à la pièce n'a pas de masse connue : la soute ne l'accepte pas.
            let Measure::Mass { quantum } = material.measure else {
                continue;
            };
            let id = material_id(content, &material.key)?;
            // Seule la place commune limite le chargement.
            stores.open(inventory, id, u64::MAX, initial.get(&id).copied().unwrap_or(0))?;
            stores.set_unit_space(inventory, id, quantum.milligrams())?;
            units.push((id, quantum.milligrams()));
        }
        stores.limit_space(inventory, ship.cargo_capacity.milligrams())?;
        Ok(Self { inventory, units })
    }

    /// Stock du moteur qui contient la cargaison.
    #[must_use]
    pub fn inventory(&self) -> InventoryId {
        self.inventory
    }

    /// Masse de la cargaison, en kilogrammes. La place promise à un robot en route n'en fait pas partie.
    #[must_use]
    pub fn loaded_kg(&self, stores: &Stores) -> u64 {
        let total = |(id, unit): &(ResourceId, u64)| {
            let balance = stores.balance(self.inventory, *id);
            balance.map_or(0, |balance| balance.total * unit)
        };
        self.units.iter().map(total).sum::<u64>() / MILLIGRAMS_PER_KG
    }

    /// Matériaux admis, avec la masse d'une unité de stock en milligrammes.
    pub(crate) fn units(&self) -> &[(ResourceId, u64)] {
        &self.units
    }

    /// Cargaison que contient la soute pleine, en kilogrammes.
    #[must_use]
    pub fn capacity_kg(&self, stores: &Stores) -> u64 {
        stores
            .space(self.inventory)
            .map_or(0, |space| space.capacity / MILLIGRAMS_PER_KG)
    }

    /// Place libre, en kilogrammes. La place promise à un robot en route n'est plus libre.
    #[must_use]
    pub fn free_kg(&self, stores: &Stores) -> u64 {
        stores
            .space(self.inventory)
            .map_or(0, |space| space.free() / MILLIGRAMS_PER_KG)
    }

    /// Prépare le chargement de `mass` de `material`, pris dans le stock `from`.
    ///
    /// # Errors
    /// Refuse un matériau inconnu ou une masse indivisible.
    pub fn loading(
        &self,
        content: &Content,
        from: InventoryId,
        material: &str,
        mass: Mass,
    ) -> Result<Move, CargoError> {
        Ok((line(content, from, material, mass)?, self.inventory))
    }

    /// Prépare le déchargement de `mass` de `material` dans le stock `to`.
    ///
    /// # Errors
    /// Refuse un matériau inconnu ou une masse indivisible.
    pub fn unloading(
        &self,
        content: &Content,
        to: InventoryId,
        material: &str,
        mass: Mass,
    ) -> Result<Move, CargoError> {
        Ok((line(content, self.inventory, material, mass)?, to))
    }
}

fn line(content: &Content, from: InventoryId, material: &str, mass: Mass) -> Result<Line, CargoError> {
    let id = material_id(content, material)?;
    Ok(Line::new(from, id, amount(content, id, mass)?))
}

pub(crate) fn material_id(content: &Content, key: &str) -> Result<ResourceId, CargoError> {
    content
        .catalog()
        .resource_id(key)
        .ok_or_else(|| CargoError::UnknownMaterial(key.to_owned()))
}

pub(crate) fn amount(content: &Content, id: ResourceId, mass: Mass) -> Result<u64, CargoError> {
    content
        .catalog()
        .resource(id)
        .and_then(|resource| resource.amount_of(mass))
        .ok_or(CargoError::Indivisible)
}
