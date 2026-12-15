//! Output backdrop in display space. Environment lighting is independent of it.
use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Background {
    #[default]
    Studio,
    Transparent,
    /// Exact 8-bit sRGB, independent of camera exposure.
    Solid([u8; 3]),
}

impl Background {
    pub fn is_transparent(self) -> bool {
        self == Self::Transparent
    }

    pub fn rgba(self, studio: [u8; 4]) -> [u8; 4] {
        match self {
            Self::Studio => studio,
            Self::Transparent => [0; 4],
            Self::Solid([r, g, b]) => [r, g, b, 255],
        }
    }
}

impl FromStr for Background {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "studio" => Ok(Self::Studio),
            "transparent" => Ok(Self::Transparent),
            _ => {
                let color = value
                    .strip_prefix('#')
                    .filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .and_then(|s| u32::from_str_radix(s, 16).ok())
                    .ok_or("expected background studio, transparent or #RRGGBB")?;
                let [_, r, g, b] = color.to_be_bytes();
                Ok(Self::Solid([r, g, b]))
            }
        }
    }
}

impl fmt::Display for Background {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Studio => f.write_str("studio"),
            Self::Transparent => f.write_str("transparent"),
            Self::Solid([r, g, b]) => write!(f, "#{r:02X}{g:02X}{b:02X}"),
        }
    }
}
