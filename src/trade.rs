//! Argent du joueur : compte, dette, prix du quai et but de la mission.

use simwright::{engine::SimTime, units::Mass};

/// Conditions d'argent au départ, en crédits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Money {
    pub credits: u64,
    pub debt: u64,
    /// Première échéance, au plus égale à la dette, et heure où elle est prélevée.
    pub payment: u64,
    pub payment_hour: u64,
    /// Prix de la révision du moteur.
    pub overhaul: u64,
    /// Argent à posséder à la fin, révision et échéance payées.
    pub goal: u64,
}

/// Où en est l'échéance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Payment {
    Due,
    Paid,
    /// Le compte était trop bas à la date prévue.
    Missed,
}

/// Où en est la mission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Running,
    Won,
    Lost,
}

impl Outcome {
    /// Clé du texte affiché.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Running => "mission.running",
            Self::Won => "mission.won",
            Self::Lost => "mission.lost",
        }
    }
}

/// Ce que le quai a acheté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sale {
    pub material: String,
    pub mass_kg: u64,
    pub credits: u64,
}

/// Compte du joueur.
#[derive(Debug, Clone)]
pub struct Account {
    terms: Money,
    credits: u64,
    debt: u64,
    overhauled: bool,
    payment: Payment,
    /// Le but a été atteint : dépenser ensuite ne l'annule pas.
    won: bool,
}

const MILLIGRAMS_PER_TONNE: u128 = 1_000_000_000;

/// Prix payé pour une masse, arrondi au crédit supérieur.
pub(crate) fn cost(mass: Mass, credits_t: u64) -> u64 {
    let exact = u128::from(mass.milligrams()) * u128::from(credits_t);
    u64::try_from(exact.div_ceil(MILLIGRAMS_PER_TONNE)).unwrap_or(u64::MAX)
}

/// Prix reçu pour une masse, arrondi au crédit inférieur : acheter puis revendre ne rapporte rien.
pub(crate) fn worth(mass: Mass, credits_t: u64) -> u64 {
    let exact = u128::from(mass.milligrams()) * u128::from(credits_t);
    u64::try_from(exact / MILLIGRAMS_PER_TONNE).unwrap_or(u64::MAX)
}

impl Account {
    pub(crate) fn new(terms: Money) -> Self {
        Self {
            terms,
            credits: terms.credits,
            debt: terms.debt,
            overhauled: false,
            payment: Payment::Due,
            won: false,
        }
    }

    #[must_use]
    pub fn terms(&self) -> Money {
        self.terms
    }

    #[must_use]
    pub fn credits(&self) -> u64 {
        self.credits
    }

    #[must_use]
    pub fn debt(&self) -> u64 {
        self.debt
    }

    #[must_use]
    pub fn is_overhauled(&self) -> bool {
        self.overhauled
    }

    #[must_use]
    pub fn payment(&self) -> Payment {
        self.payment
    }

    /// Date de l'échéance, tant qu'elle reste à payer.
    #[must_use]
    pub fn due(&self) -> Option<SimTime> {
        let date = self.terms.payment_hour.saturating_mul(3_600_000_000_000);
        (self.payment == Payment::Due).then_some(SimTime(date))
    }

    #[must_use]
    pub fn outcome(&self) -> Outcome {
        match self.payment {
            Payment::Missed => Outcome::Lost,
            _ if self.won => Outcome::Won,
            _ => Outcome::Running,
        }
    }

    /// Retient que le but est atteint.
    fn check_goal(&mut self) {
        self.won |= self.payment == Payment::Paid && self.overhauled && self.credits >= self.terms.goal;
    }

    /// Plus grand nombre d'unités payables, pour une masse d'unité et un prix à la tonne.
    pub(crate) fn affordable(&self, unit: Mass, credits_t: u64) -> u64 {
        let price = u128::from(unit.milligrams()) * u128::from(credits_t);
        let units = (u128::from(self.credits) * MILLIGRAMS_PER_TONNE).checked_div(price);
        units.map_or(u64::MAX, |units| u64::try_from(units).unwrap_or(u64::MAX))
    }

    /// Retire une somme, ou ne change rien et rend faux.
    pub(crate) fn spend(&mut self, amount: u64) -> bool {
        let left = self.credits.checked_sub(amount);
        self.credits = left.unwrap_or(self.credits);
        left.is_some()
    }

    pub(crate) fn earn(&mut self, amount: u64) {
        self.credits = self.credits.saturating_add(amount);
        self.check_goal();
    }

    /// Rend une somme prise pour un achat que le moteur a refusé.
    pub(crate) fn refund(&mut self, amount: u64) {
        self.credits = self.credits.saturating_add(amount);
    }

    pub(crate) fn overhaul(&mut self) -> bool {
        self.overhauled = self.overhauled || self.spend(self.terms.overhaul);
        self.check_goal();
        self.overhauled
    }

    /// Paie l'échéance si le compte suffit.
    pub(crate) fn pay(&mut self) -> bool {
        if self.payment == Payment::Due && self.spend(self.terms.payment) {
            self.debt -= self.terms.payment;
            self.payment = Payment::Paid;
            self.check_goal();
        }
        self.payment == Payment::Paid
    }

    /// Prélève l'échéance à sa date.
    pub(crate) fn collect(&mut self) -> Payment {
        if !self.pay() {
            self.payment = Payment::Missed;
        }
        self.payment
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_never_gives_money() {
        let mass = |kilograms| Mass::from_kilograms(kilograms).unwrap_or_default();
        assert_eq!((cost(mass(6_000), 120), worth(mass(6_000), 120)), (720, 720));
        assert_eq!((cost(mass(1), 120), worth(mass(1), 120)), (1, 0));
    }

    #[test]
    fn affordable_units_can_be_paid() {
        let account = Account::new(Money {
            credits: 100,
            debt: 0,
            payment: 0,
            payment_hour: 1,
            overhaul: 1,
            goal: 1,
        });
        let unit = Mass::from_kilograms(1).unwrap_or_default();
        assert_eq!(account.affordable(unit, 120), 833);
        assert_eq!(account.affordable(unit, 0), u64::MAX);
    }
}
