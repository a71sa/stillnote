use serde::{Deserialize, Serialize};
use windows_sys::Win32::Globalization::{
    C2_LEFTTORIGHT, C2_RIGHTTOLEFT, CT_CTYPE2, GetStringTypeW,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    #[default]
    Auto,
    LeftToRight,
    RightToLeft,
}

impl Direction {
    pub fn for_text(self, text: &str) -> Option<Self> {
        if self != Self::Auto {
            return Some(self);
        }
        // Classify short runs so ordinary text needs no allocation, even on long lines.
        let mut units = text.encode_utf16();
        loop {
            let mut input = [0; 65];
            let mut classes = [0; 65];
            let mut len = 0;
            for unit in units.by_ref().take(64) {
                input[len] = unit;
                len += 1;
            }
            if len == 0 {
                return None;
            }
            if (0xd800..=0xdbff).contains(&input[len - 1])
                && let Some(unit) = units.next()
            {
                input[len] = unit;
                len += 1;
            }
            let success = unsafe {
                GetStringTypeW(CT_CTYPE2, input.as_ptr(), len as i32, classes.as_mut_ptr())
            };
            if success == 0 {
                return None;
            }
            if let Some(direction) =
                classes[..len]
                    .iter()
                    .find_map(|&class| match u32::from(class) {
                        C2_LEFTTORIGHT => Some(Self::LeftToRight),
                        C2_RIGHTTOLEFT => Some(Self::RightToLeft),
                        _ => None,
                    })
            {
                return Some(direction);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Direction::*;

    #[test]
    fn first_strong_character_sets_direction() {
        assert_eq!(Auto.for_text("123 — فارسی and English"), Some(RightToLeft));
        assert_eq!(Auto.for_text("日本語 / فارسی"), Some(LeftToRight));
        assert_eq!(Auto.for_text("… 123"), None);
        assert_eq!(LeftToRight.for_text("فارسی"), Some(LeftToRight));
    }
}
