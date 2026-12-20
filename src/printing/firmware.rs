//! How G90/G91 interact with the extruder mode selected by M82/M83.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Firmware {
    Marlin,
    Klipper,
    RepRap,
}

impl Firmware {
    pub(super) fn parse(name: &str) -> Result<Self, String> {
        match name {
            "marlin" | "marlin2" => Ok(Self::Marlin),
            "klipper" => Ok(Self::Klipper),
            "reprapfirmware" => Ok(Self::RepRap),
            _ => Err("unknown FDM firmware".into()),
        }
    }
}
