use rand::Rng;
use rand_distr::StandardNormal;

pub use crate::ecs::Genes;

impl Default for Genes {
    fn default() -> Self {
        Self::new()
    }
}

impl Genes {
    pub fn new() -> Self {
        let mut rng = rand::rng();
        Self::random_with_rng(&mut rng)
    }

    pub fn random_with_rng<R: Rng + ?Sized>(rng: &mut R) -> Self {
        Self {
            speed: rng.random_range(1.2..3.2),
            sense_range: rng.random_range(70.0..160.0),
            size: rng.random_range(0.9..1.3),
            energy_efficiency: rng.random_range(0.8..1.2),
            reproduction_threshold: rng.random_range(65.0..95.0),
            mutation_rate: rng.random_range(0.02..0.08),
            aggression: rng.random_range(0.2..0.8),
            color_hue: rng.random_range(0.0..360.0),
            is_predator: rng.random_range(0.0..0.8),
            hunting_speed: rng.random_range(1.0..2.0),
            attack_power: rng.random_range(0.5..1.5),
            defense: rng.random_range(0.5..1.5),
            stealth: rng.random_range(0.0..1.0),
            pack_mentality: rng.random_range(0.0..1.0),
            territory_size: rng.random_range(50.0..150.0),
            metabolism: rng.random_range(0.8..1.4),
            intelligence: rng.random_range(0.5..1.5),
            stamina: rng.random_range(0.5..1.5),
            personal_space: rng.random_range(20.0..60.0),
        }
    }

    pub fn inherit_from(&self, other: &Genes, mutation_rate: f64) -> Self {
        let mut rng = rand::rng();
        self.inherit_from_with_rng(other, mutation_rate, &mut rng)
    }

    pub fn inherit_from_with_rng<R: Rng + ?Sized>(
        &self,
        other: &Genes,
        mutation_rate: f64,
        rng: &mut R,
    ) -> Self {
        Self {
            speed: self.mutate_gene(self.speed, other.speed, mutation_rate, rng, 0.1, 3.0),
            sense_range: self.mutate_gene(
                self.sense_range,
                other.sense_range,
                mutation_rate,
                rng,
                5.0,
                150.0,
            ),
            size: self.mutate_gene(self.size, other.size, mutation_rate, rng, 0.3, 2.5),
            energy_efficiency: self.mutate_gene(
                self.energy_efficiency,
                other.energy_efficiency,
                mutation_rate,
                rng,
                0.1,
                2.5,
            ),
            reproduction_threshold: self.mutate_gene(
                self.reproduction_threshold,
                other.reproduction_threshold,
                mutation_rate,
                rng,
                10.0,
                200.0,
            ),
            mutation_rate: self.mutate_gene(
                self.mutation_rate,
                other.mutation_rate,
                mutation_rate,
                rng,
                0.001,
                0.3,
            ),
            aggression: self.mutate_gene(
                self.aggression,
                other.aggression,
                mutation_rate,
                rng,
                0.0,
                1.0,
            ),
            color_hue: self.mutate_gene(
                self.color_hue,
                other.color_hue,
                mutation_rate,
                rng,
                0.0,
                360.0,
            ),
            is_predator: self.mutate_gene(
                self.is_predator,
                other.is_predator,
                mutation_rate,
                rng,
                0.0,
                1.0,
            ),
            hunting_speed: self.mutate_gene(
                self.hunting_speed,
                other.hunting_speed,
                mutation_rate,
                rng,
                0.5,
                3.0,
            ),
            attack_power: self.mutate_gene(
                self.attack_power,
                other.attack_power,
                mutation_rate,
                rng,
                0.1,
                3.0,
            ),
            defense: self.mutate_gene(self.defense, other.defense, mutation_rate, rng, 0.1, 3.0),
            stealth: self.mutate_gene(self.stealth, other.stealth, mutation_rate, rng, 0.0, 1.0),
            pack_mentality: self.mutate_gene(
                self.pack_mentality,
                other.pack_mentality,
                mutation_rate,
                rng,
                0.0,
                1.0,
            ),
            territory_size: self.mutate_gene(
                self.territory_size,
                other.territory_size,
                mutation_rate,
                rng,
                10.0,
                300.0,
            ),
            metabolism: self.mutate_gene(
                self.metabolism,
                other.metabolism,
                mutation_rate,
                rng,
                0.1,
                3.0,
            ),
            intelligence: self.mutate_gene(
                self.intelligence,
                other.intelligence,
                mutation_rate,
                rng,
                0.1,
                3.0,
            ),
            stamina: self.mutate_gene(self.stamina, other.stamina, mutation_rate, rng, 0.1, 3.0),
            personal_space: self.mutate_gene(
                self.personal_space,
                other.personal_space,
                mutation_rate,
                rng,
                5.0,
                100.0,
            ),
        }
    }

    fn mutate_gene<R: Rng + ?Sized>(
        &self,
        gene1: f64,
        gene2: f64,
        mutation_rate: f64,
        rng: &mut R,
        min: f64,
        max: f64,
    ) -> f64 {
        let blend_factor = rng.random_range(0.3..0.7);
        let mut gene = gene1 * blend_factor + gene2 * (1.0 - blend_factor);

        if rng.random::<f64>() < mutation_rate {
            gene += rng.sample::<f64, _>(StandardNormal) * 0.05;
        }

        gene.clamp(min, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};

    fn assert_genes_in_inherited_bounds(genes: &Genes) {
        assert!((0.1..=3.0).contains(&genes.speed));
        assert!((5.0..=150.0).contains(&genes.sense_range));
        assert!((0.3..=2.5).contains(&genes.size));
        assert!((0.1..=2.5).contains(&genes.energy_efficiency));
        assert!((10.0..=200.0).contains(&genes.reproduction_threshold));
        assert!((0.001..=0.3).contains(&genes.mutation_rate));
        assert!((0.0..=1.0).contains(&genes.aggression));
        assert!((0.0..=360.0).contains(&genes.color_hue));
        assert!((0.0..=1.0).contains(&genes.is_predator));
        assert!((0.5..=3.0).contains(&genes.hunting_speed));
        assert!((0.1..=3.0).contains(&genes.attack_power));
        assert!((0.1..=3.0).contains(&genes.defense));
        assert!((0.0..=1.0).contains(&genes.stealth));
        assert!((0.0..=1.0).contains(&genes.pack_mentality));
        assert!((10.0..=300.0).contains(&genes.territory_size));
        assert!((0.1..=3.0).contains(&genes.metabolism));
        assert!((0.1..=3.0).contains(&genes.intelligence));
        assert!((0.1..=3.0).contains(&genes.stamina));
        assert!((5.0..=100.0).contains(&genes.personal_space));
    }

    #[test]
    fn random_genes_are_reproducible_for_same_seed_and_within_initial_bounds() {
        let mut rng_a = StdRng::seed_from_u64(123);
        let mut rng_b = StdRng::seed_from_u64(123);

        let a = Genes::random_with_rng(&mut rng_a);
        let b = Genes::random_with_rng(&mut rng_b);

        assert_eq!(a.speed.to_bits(), b.speed.to_bits());
        assert_eq!(a.color_hue.to_bits(), b.color_hue.to_bits());
        assert_eq!(a.is_predator.to_bits(), b.is_predator.to_bits());
        assert!((1.2..3.2).contains(&a.speed));
        assert!((70.0..160.0).contains(&a.sense_range));
        assert!((0.0..360.0).contains(&a.color_hue));
    }

    #[test]
    fn inherit_from_with_zero_mutation_stays_between_parent_traits() {
        let mut rng_p1 = StdRng::seed_from_u64(10);
        let mut rng_p2 = StdRng::seed_from_u64(20);
        let mut p1 = Genes::random_with_rng(&mut rng_p1);
        let mut p2 = Genes::random_with_rng(&mut rng_p2);
        p1.speed = 1.4;
        p2.speed = 2.6;
        p1.aggression = 0.2;
        p2.aggression = 0.8;

        let mut child_rng = StdRng::seed_from_u64(99);
        let child = p1.inherit_from_with_rng(&p2, 0.0, &mut child_rng);

        assert!((1.4..=2.6).contains(&child.speed));
        assert!((0.2..=0.8).contains(&child.aggression));
        assert_genes_in_inherited_bounds(&child);
    }

    #[test]
    fn inherit_from_with_full_mutation_respects_all_gene_bounds() {
        let mut rng = StdRng::seed_from_u64(777);
        let parent_a = Genes::random_with_rng(&mut rng);
        let parent_b = Genes::random_with_rng(&mut rng);

        for _ in 0..200 {
            let child = parent_a.inherit_from_with_rng(&parent_b, 1.0, &mut rng);
            assert_genes_in_inherited_bounds(&child);
        }
    }
}
