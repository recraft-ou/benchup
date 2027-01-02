//! The wood species a stock material can name, with the names people use for them.
//!
//! A species is recorded by its `key`. `shader_id` is the ring model the wood shader draws it with
//! (`0` is generic procedural wood): species without a measured model are still recorded, so a
//! project that says "ash" keeps saying it and picks up the look when a model exists.

#[derive(Debug, PartialEq, Eq)]
pub struct WoodSpecies {
    pub key: &'static str,
    pub label: &'static str,
    /// Other names (lower case) the species is called by, in English, Swedish and Latin.
    pub aliases: &'static [&'static str],
    /// Shader ring model, matching `WoodType::species` in the app; 0 draws generic wood.
    pub shader_id: u8,
}

impl WoodSpecies {
    /// A measured (or provisional) ring model exists, so the species looks like itself in the viewport.
    pub fn has_look(&self) -> bool {
        self.shader_id != 0
    }
}

pub const ALL: &[WoodSpecies] = &[
    WoodSpecies { key: "pine", label: "Scots pine", aliases: &["scots pine", "furu", "tall", "pinus sylvestris"], shader_id: 3 },
    WoodSpecies { key: "spruce", label: "Norway spruce", aliases: &["norway spruce", "gran", "picea abies"], shader_id: 4 },
    WoodSpecies { key: "sugi", label: "Sugi (Japanese cedar)", aliases: &["japanese cedar", "cryptomeria japonica"], shader_id: 1 },
    WoodSpecies { key: "hinoki", label: "Hinoki (Japanese cypress)", aliases: &["japanese cypress", "chamaecyparis obtusa"], shader_id: 2 },
    WoodSpecies { key: "oak", label: "Oak", aliases: &["ek", "white oak", "nara", "quercus"], shader_id: 8 },
    WoodSpecies { key: "ash", label: "Ash", aliases: &["ask", "fraxinus"], shader_id: 0 },
    WoodSpecies { key: "birch", label: "Birch", aliases: &["bjork", "bj\u{f6}rk", "betula"], shader_id: 0 },
    WoodSpecies { key: "beech", label: "Beech", aliases: &["bok", "fagus"], shader_id: 10 },
    WoodSpecies { key: "red oak", label: "Red oak", aliases: &["r\u{f6}dek", "quercus rubra"], shader_id: 9 },
    WoodSpecies { key: "walnut", label: "Black walnut", aliases: &["black walnut", "valn\u{f6}t", "juglans nigra"], shader_id: 5 },
    WoodSpecies { key: "cherry", label: "Cherry", aliases: &["black cherry", "k\u{f6}rsb\u{e4}r", "prunus serotina"], shader_id: 6 },
    WoodSpecies { key: "maple", label: "Maple", aliases: &["l\u{f6}nn", "acer"], shader_id: 7 },
    WoodSpecies { key: "chestnut", label: "Chestnut", aliases: &["kastanj", "kuri", "japanese chestnut", "castanea crenata"], shader_id: 11 },
    WoodSpecies { key: "ginkgo", label: "Ginkgo", aliases: &["icho", "ginkgo biloba"], shader_id: 12 },
    WoodSpecies { key: "keyaki", label: "Keyaki (Japanese zelkova)", aliases: &["zelkova", "japanese zelkova", "zelkova serrata"], shader_id: 13 },
    WoodSpecies { key: "kurumi", label: "Kurumi (Japanese walnut)", aliases: &["japanese walnut", "juglans mandshurica"], shader_id: 16 },
    WoodSpecies { key: "mizume", label: "Mizume (Japanese cherry birch)", aliases: &["japanese cherry birch", "betula grossa"], shader_id: 17 },
    WoodSpecies { key: "elm", label: "Elm", aliases: &["alm", "nire", "japanese elm", "ulmus davidiana"], shader_id: 18 },
    WoodSpecies { key: "platanus", label: "Platanus (American sycamore)", aliases: &["plane", "platan", "american sycamore", "platanus occidentalis"], shader_id: 19 },
    WoodSpecies { key: "sakura", label: "Sakura (Japanese cherry)", aliases: &["japanese cherry", "prunus serrulata"], shader_id: 20 },
    WoodSpecies { key: "tochinoki", label: "Tochinoki (Japanese horse chestnut)", aliases: &["tochi", "horse chestnut", "h\u{e4}stkastanj", "aesculus turbinata"], shader_id: 21 },
    WoodSpecies { key: "douglas fir", label: "Douglas fir", aliases: &["douglasgran", "pseudotsuga menziesii"], shader_id: 0 },
    WoodSpecies { key: "cypress", label: "Cypress", aliases: &["bald cypress", "taxodium distichum"], shader_id: 0 },
    WoodSpecies { key: "cedar", label: "Western red cedar", aliases: &["thuja plicata"], shader_id: 0 },
];

/// Looks a species up by key, label or alias, ignoring case and surrounding space.
pub fn find(name: &str) -> Option<&'static WoodSpecies> {
    let name = name.trim().to_lowercase();
    ALL.iter().find(|s| s.key == name || s.label.to_lowercase() == name || s.aliases.contains(&name.as_str()))
}

/// The species whose shader ring model has this id (`0` and unknown ids have none).
pub fn by_shader_id(id: u8) -> Option<&'static WoodSpecies> {
    ALL.iter().find(|s| s.shader_id != 0 && s.shader_id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_resolve_in_any_case_and_language() {
        assert_eq!(find("Pine").map(|s| s.key), Some("pine"));
        assert_eq!(find("  FURU ").map(|s| s.key), Some("pine"));
        assert_eq!(find("Norway spruce").map(|s| s.key), Some("spruce"));
        assert_eq!(find("Ek").map(|s| s.key), Some("oak"));
        assert_eq!(find("bj\u{f6}rk").map(|s| s.key), Some("birch"));
        assert!(find("mahogany").is_none());
    }

    #[test]
    fn keys_aliases_and_shader_ids_are_unique() {
        let mut names = std::collections::BTreeSet::new();
        let mut ids = std::collections::BTreeSet::new();
        for s in ALL {
            for n in std::iter::once(&s.key).chain(s.aliases) {
                assert!(names.insert(*n), "{n} names two species");
            }
            assert!(s.shader_id == 0 || ids.insert(s.shader_id), "shader id {} is used twice", s.shader_id);
        }
    }

    #[test]
    fn species_with_a_ring_model_are_found_by_shader_id() {
        assert_eq!(by_shader_id(3).map(|s| s.key), Some("pine"));
        assert!(by_shader_id(0).is_none());
        assert!(find("ash").is_some_and(|s| !s.has_look()));
    }
}
