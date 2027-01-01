//! Soute d'un vaisseau, tenue par les stocks du moteur.
//!
//! Le moteur borne chaque ressource séparément. Dans une soute, tous les matériaux partagent la même place :
//! cette place est donc une ressource, prise au chargement et rendue au déchargement.

use std::collections::BTreeMap;

use simwright::{
    resources::{InventoryId, Line, Refusal, ResourceId, Stores},
    units::Mass,
};

use crate::content::{Content, Ship};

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
        Self::Stores(refusal)
    }
}

/// Soute d'un exemplaire de vaisseau.
#[derive(Debug)]
pub struct Hold {
    inventory: InventoryId,
    space: ResourceId,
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
        let space = content.cargo_space();
        let inventory = stores.add_inventory()?;
        let capacity = amount(content, space, ship.cargo_capacity)?;
        let mut free = capacity;
        let mut initial = BTreeMap::new();
        for (key, mass) in cargo {
            let id = material_id(content, key)?;
            free = free
                .checked_sub(amount(content, space, *mass)?)
                .ok_or(CargoError::Full { free_kg: free })?;
            if initial
                .insert(key.as_str(), amount(content, id, *mass)?)
                .is_some()
            {
                return Err(Refusal::AlreadyStored(inventory, id).into());
            }
        }
        stores.open(inventory, space, capacity, free)?;
        for material in content.materials() {
            let id = material_id(content, &material.key)?;
            // La place commune arrête le chargement avant cette borne.
            let quantity = initial.get(material.key.as_str()).copied().unwrap_or(0);
            stores.open(inventory, id, u64::MAX, quantity)?;
        }
        Ok(Self { inventory, space })
    }

    /// Stock du moteur qui contient la cargaison.
    #[must_use]
    pub fn inventory(&self) -> InventoryId {
        self.inventory
    }

    /// Masse de la cargaison, en kilogrammes.
    #[must_use]
    pub fn loaded_kg(&self, stores: &Stores) -> u64 {
        stores
            .balance(self.inventory, self.space)
            .map_or(0, |balance| balance.capacity - balance.total)
    }

    /// Place libre, en kilogrammes.
    #[must_use]
    pub fn free_kg(&self, stores: &Stores) -> u64 {
        stores
            .balance(self.inventory, self.space)
            .map_or(0, |balance| balance.free())
    }

    /// Prend `mass` de `material` dans le stock `from`.
    ///
    /// # Errors
    /// Refuse un matériau inconnu, une masse indivisible, une soute trop pleine ou un stock insuffisant.
    pub fn load(
        &self,
        stores: &mut Stores,
        content: &Content,
        from: InventoryId,
        material: &str,
        mass: Mass,
    ) -> Result<(), CargoError> {
        let (id, quantity, space) = self.amounts(content, material, mass)?;
        let job = stores
            .reserve(
                &[
                    Line::new(from, id, quantity),
                    Line::new(self.inventory, self.space, space),
                ],
                &[Line::new(self.inventory, id, quantity)],
            )
            .map_err(|refusal| match refusal {
                Refusal::NotEnoughStock { needed, free } if needed.resource == self.space => {
                    CargoError::Full { free_kg: free }
                }
                other => other.into(),
            })?;
        Ok(stores.complete(job)?)
    }

    /// Dépose `mass` de `material` dans le stock `to`.
    ///
    /// # Errors
    /// Refuse un matériau inconnu, une masse indivisible, une cargaison insuffisante ou un stock plein.
    pub fn unload(
        &self,
        stores: &mut Stores,
        content: &Content,
        to: InventoryId,
        material: &str,
        mass: Mass,
    ) -> Result<(), CargoError> {
        let (id, quantity, space) = self.amounts(content, material, mass)?;
        let job = stores.reserve(
            &[Line::new(self.inventory, id, quantity)],
            &[
                Line::new(to, id, quantity),
                Line::new(self.inventory, self.space, space),
            ],
        )?;
        Ok(stores.complete(job)?)
    }

    /// Matériau, quantité à déplacer et place occupée.
    fn amounts(
        &self,
        content: &Content,
        material: &str,
        mass: Mass,
    ) -> Result<(ResourceId, u64, u64), CargoError> {
        let id = material_id(content, material)?;
        Ok((id, amount(content, id, mass)?, amount(content, self.space, mass)?))
    }
}

pub(crate) fn material_id(content: &Content, key: &str) -> Result<ResourceId, CargoError> {
    content
        .catalog()
        .resource_id(key)
        .filter(|id| *id != content.cargo_space())
        .ok_or_else(|| CargoError::UnknownMaterial(key.to_owned()))
}

pub(crate) fn amount(content: &Content, id: ResourceId, mass: Mass) -> Result<u64, CargoError> {
    content
        .catalog()
        .resource(id)
        .and_then(|resource| resource.amount_of(mass))
        .ok_or(CargoError::Indivisible)
}
