//! The Arduino pin behind each input and output, by which people find it on
//! the board, as the public Cockpit-XP wiki lists them:
//! <https://wiki.cockpit-xp.de/xpdashboard/doku/03_Hardware/Arduino-Due/>.

use super::protocol::Board;

/// Inputs 1 to 25, the same on every board configuration.
pub const COMMON_INPUTS: [&str; 25] = [
    "D3", "D9", "D8", "D7", "D6", "D5", "D4", "D10", "D33", "D34", "D35", "D36", "D37", "D38",
    "D39", "D40", "D41", "D51", "D50", "D49", "D48", "D47", "D46", "D45", "D44",
];

/// The inputs from 26 on beside 15 outputs.
const INPUTS_32: [&str; 7] = ["D17", "D16", "D23", "D24", "D31", "D42", "D43"];

/// The inputs from 26 on without outputs; empty where nothing is connected.
const INPUTS_47: [&str; 23] = [
    "D2", "", "D22", "D52", "D53", "D11", "D12", "D14", "D15", "D25", "D26", "D27", "D28", "D29",
    "D30", "D32", "D17", "D16", "D23", "D24", "D31", "D42", "D43",
];

/// Outputs 1 to 15.
const OUTPUTS: [&str; 15] = [
    "D25", "D26", "D27", "D28", "D14", "D15", "D29", "D11", "D12", "D30", "D32", "D2", "D22",
    "D52", "D53",
];

/// The Arduino pin of input `number`, if `board` has that input.
pub(super) fn input(board: Board, number: u8) -> Option<&'static str> {
    let further: &[&str] = match board {
        Board::Inputs32Outputs15 => &INPUTS_32,
        Board::Inputs47 => &INPUTS_47,
        Board::Unknown(_) => return None,
    };
    let index = usize::from(number).checked_sub(1)?;
    let pin = COMMON_INPUTS.iter().chain(further).nth(index)?;
    Some(*pin).filter(|pin| !pin.is_empty())
}

/// The Arduino pin of output `number`, if `board` has that output.
pub(super) fn output(board: Board, number: u8) -> Option<&'static str> {
    let index = usize::from(number).checked_sub(1)?;
    let outputs: &[&str] = match board {
        Board::Inputs32Outputs15 => &OUTPUTS,
        Board::Inputs47 | Board::Unknown(_) => &[],
    };
    outputs.get(index).copied()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const BOARDS: [Board; 2] = [Board::Inputs32Outputs15, Board::Inputs47];

    #[test]
    fn exactly_the_inputs_and_outputs_a_board_has_are_named() {
        for board in BOARDS {
            for number in 0..=u8::MAX {
                assert_eq!(
                    input(board, number).is_some(),
                    board.has_input(number),
                    "{board:?}, input {number}"
                );
                assert_eq!(
                    output(board, number).is_some(),
                    (1..=board.outputs()).contains(&number),
                    "{board:?}, output {number}"
                );
            }
        }
    }

    #[test]
    fn no_pin_of_a_board_has_two_uses() {
        for board in BOARDS {
            let inputs = (1..=board.last_input()).filter_map(|number| input(board, number));
            let outputs = (1..=board.outputs()).filter_map(|number| output(board, number));
            let mut seen = HashSet::new();
            for pin in inputs.chain(outputs) {
                assert!(seen.insert(pin), "{board:?}: {pin} twice");
            }
            assert_eq!(seen.len(), 47, "{board:?}");
        }
    }

    #[test]
    fn inputs_differ_between_the_boards_from_26_on() {
        let [with_outputs, without] = BOARDS;
        assert_eq!(input(with_outputs, 3), Some("D8"));
        assert_eq!(input(without, 25), Some("D44"));
        assert_eq!(input(with_outputs, 26), Some("D17"));
        assert_eq!(input(without, 26), Some("D2"));
        assert_eq!(input(with_outputs, 32), Some("D43"));
        assert_eq!(input(without, 48), Some("D43"));
        assert_eq!(output(with_outputs, 3), Some("D27"));
    }

    /// The UI names the inputs of a controller never connected yet, so it
    /// takes them from a file made here.
    #[test]
    fn the_pins_file_is_up_to_date() {
        const PINS_FILE: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../schemas/slotpilot.cockpitxp-due-pins.json"
        );
        // The names need no escaping, so Rust writes them as JSON does.
        let made = format!(
            "{{\n  \"$comment\": \"The names of the Cockpit-XP Arduino Due's inputs from 1 on, as \
             far as they are the same on every variant, for the UI. Made by the test \
             the_pins_file_is_up_to_date of slotpilot-cc-cockpitxp; never edited by hand.\",\n  \
             \"common_inputs\": {COMMON_INPUTS:?}\n}}\n"
        );
        if std::env::var_os("UPDATE_PINS").is_some() {
            std::fs::write(PINS_FILE, &made).unwrap();
        }
        let file = std::fs::read_to_string(PINS_FILE).unwrap_or_default();
        assert!(
            file == made,
            "schemas/slotpilot.cockpitxp-due-pins.json is not what the code says; write it anew \
             with `UPDATE_PINS=1 cargo test -p slotpilot-cc-cockpitxp the_pins_file`"
        );
    }
}
