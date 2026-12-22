//! Android key codes to Tvio's buttons.

use tvio_core::Key;

/// Buttons Tvio uses. Anything else, such as volume and power, is left to the system.
pub fn button(code: i32) -> Option<Key> {
    Some(match code {
        // D-pad, keyboard, and game controllers (A, B, X, Start).
        19 => Key::Up,
        20 => Key::Down,
        21 => Key::Left,
        22 => Key::Right,
        23 | 62 | 66 | 96 | 160 => Key::Ok,
        4 | 97 | 111 => Key::Back,
        // Menu, X, Start, and Info, which some remotes have instead of Menu.
        82 | 99 | 108 | 165 => Key::Menu,
        3 => Key::Home,
        92 | 166 => Key::PageUp,
        93 | 167 => Key::PageDown,
        7..=16 => Key::Digit((code - 7) as u8),
        144..=153 => Key::Digit((code - 144) as u8),
        183 => Key::Red,
        184 => Key::Green,
        185 => Key::Yellow,
        186 => Key::Blue,
        // The remote's buttons for one app each. HomeKeyService.java counts them the same way.
        188..=203 => Key::App((code - 187) as u8),
        289..=304 => Key::App((code - 272) as u8),
        313..=316 => Key::App((code - 280) as u8),
        84 => Key::Search,
        176 => Key::Settings,
        // F3 on a keyboard, so the overlay can be opened without going through settings.
        133 => Key::Hud,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_can_be_pressed_and_volume_is_left_alone() {
        let all: Vec<Key> = (0..320).filter_map(button).collect();
        for want in ["up", "down", "left", "right", "ok", "back", "menu", "home", "pageup", "pagedown"] {
            assert!(all.iter().any(|k| k.name() == want), "{want}");
        }
        for want in ["0", "9", "red", "green", "yellow", "blue", "search", "settings", "hud"] {
            assert!(all.iter().any(|k| k.name() == want), "{want}");
        }
        assert_eq!(button(7), Some(Key::Digit(0)));
        assert_eq!(button(153), Some(Key::Digit(9)));
        // YouTube, Netflix and the star on a Google TV Streamer's remote.
        assert_eq!([190, 191, 313].map(button), [Some(Key::App(3)), Some(Key::App(4)), Some(Key::App(33))]);
        assert!(all.iter().all(|k| Key::from_name(k.name()) == Some(*k)), "saved under its own name");
        // Volume up, volume down, power, mute, play/pause.
        assert!([24, 25, 26, 164, 85].into_iter().all(|c| button(c).is_none()));
    }
}
