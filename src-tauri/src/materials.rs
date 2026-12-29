//! Speed and power for each material, from the engraving tables in the COMGO Z1 user
//! manual (v1.1, "Engraving Parameters"). PhotonFinish picks these so nobody has to.

use serde::{Deserialize, Serialize};

/// Which laser module is fitted. The manual gives a separate table for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Module {
    #[serde(rename = "5w")]
    FiveWatt,
    #[serde(rename = "10w")]
    TenWatt,
}

/// Engraving settings for one material.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Material {
    pub id: &'static str,
    pub name: &'static str,
    /// A colour for the on-screen preview, as a CSS hex value.
    pub swatch: &'static str,
    /// Preparation the manual says this material needs, if any.
    pub note: Option<&'static str>,
    /// (speed in mm/min, power in percent) for the 5 W module.
    five_watt: (f64, f64),
    /// (speed in mm/min, power in percent) for the 10 W module.
    ten_watt: (f64, f64),
}

impl Material {
    /// Speed in millimetres per minute.
    pub fn speed(&self, module: Module) -> f64 {
        self.settings(module).0
    }

    /// Laser power in the controller's S units, 0–1000.
    pub fn power(&self, module: Module) -> f64 {
        self.settings(module).1 * 10.0
    }

    fn settings(&self, module: Module) -> (f64, f64) {
        match module {
            Module::FiveWatt => self.five_watt,
            Module::TenWatt => self.ten_watt,
        }
    }
}

const PAINT_NOTE: &str = "Paint the surface black first (or cover it with heat-transfer paper), or the laser will pass straight through.";
const STEEL_NOTE: &str = "Color the surface black first with a permanent marker or matte black paint, or the laser will leave no mark. Wipe it off with rubbing alcohol afterwards.";
const PAPER_NOTE: &str = "Cover the surface with heat-transfer paper first.";
const CLEAR_NOTE: &str = "If the acrylic is see-through, paint it black first.";

pub const MATERIALS: &[Material] = &[
    Material { id: "wood", name: "Wood board", swatch: "#d9b382", note: None, five_watt: (2500.0, 100.0), ten_watt: (5000.0, 100.0) },
    Material { id: "solid-wood", name: "Solid wood", swatch: "#c49a6c", note: None, five_watt: (2500.0, 100.0), ten_watt: (5000.0, 100.0) },
    Material { id: "bamboo", name: "Bamboo", swatch: "#e3c98f", note: None, five_watt: (2500.0, 100.0), ten_watt: (5000.0, 100.0) },
    Material { id: "leather", name: "Leather", swatch: "#a9744f", note: None, five_watt: (2000.0, 100.0), ten_watt: (4500.0, 100.0) },
    Material { id: "fabric", name: "Fabric", swatch: "#d8d2c4", note: None, five_watt: (5000.0, 40.0), ten_watt: (5000.0, 20.0) },
    Material { id: "acrylic", name: "Acrylic", swatch: "#cfd6dc", note: Some(CLEAR_NOTE), five_watt: (1500.0, 100.0), ten_watt: (2500.0, 100.0) },
    Material { id: "anodized", name: "Anodized metal", swatch: "#8b97a6", note: None, five_watt: (800.0, 100.0), ten_watt: (1500.0, 100.0) },
    Material { id: "steel", name: "Stainless steel", swatch: "#b8bcc2", note: Some(STEEL_NOTE), five_watt: (300.0, 100.0), ten_watt: (600.0, 100.0) },
    Material { id: "glass", name: "Glass", swatch: "#bcd3d6", note: Some(PAINT_NOTE), five_watt: (700.0, 100.0), ten_watt: (1200.0, 100.0) },
    Material { id: "ceramic", name: "Ceramic", swatch: "#e6e1d8", note: Some(PAPER_NOTE), five_watt: (700.0, 100.0), ten_watt: (1200.0, 100.0) },
];

pub fn find(id: &str) -> Option<&'static Material> {
    MATERIALS.iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_match_the_manual() {
        let wood = find("wood").unwrap();
        assert_eq!((wood.speed(Module::FiveWatt), wood.power(Module::FiveWatt)), (2500.0, 1000.0));
        assert_eq!((wood.speed(Module::TenWatt), wood.power(Module::TenWatt)), (5000.0, 1000.0));
        let fabric = find("fabric").unwrap();
        assert_eq!(fabric.power(Module::FiveWatt), 400.0);
        assert_eq!(fabric.power(Module::TenWatt), 200.0);
    }

    #[test]
    fn power_never_exceeds_the_controllers_maximum() {
        for material in MATERIALS {
            for module in [Module::FiveWatt, Module::TenWatt] {
                assert!(material.power(module) <= 1000.0);
                assert!(material.speed(module) > 0.0);
            }
        }
    }
}
