//! SlotPilot's icon in the sizes trays ask for, scaled by `build.rs`.

/// An image of `size` × `size` pixels, four bytes (RGBA) each.
#[derive(Debug, Clone, Copy)]
pub struct Icon {
    pub size: u32,
    pub rgba: &'static [u8],
}

macro_rules! icon {
    ($size:literal) => {
        Icon {
            size: $size,
            rgba: include_bytes!(concat!(env!("OUT_DIR"), "/icon-", $size, ".rgba")),
        }
    };
}

/// The smallest first.
pub const ICONS: [Icon; 4] = [icon!(22), icon!(32), icon!(48), icon!(64)];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icons_have_every_pixel() {
        for icon in ICONS {
            assert_eq!(icon.rgba.len(), (icon.size * icon.size * 4) as usize);
            assert!(icon.rgba.iter().any(|byte| *byte != 0));
        }
    }
}
