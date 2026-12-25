//! Generic coding state machine (port of `nsCodingStateMachine`).
//!
//! Each encoding has a model: a byte→class table, a state transition table
//! indexed by `state * class_factor + class`, and a per-class character
//! byte length. The three generic states are `eStart`/`eError`/`eItsMe`
//! (0/1/2); everything above 2 is model-specific intermediate state.

use crate::data::sm::SmModel;

pub(crate) const E_START: u32 = 0;
#[allow(dead_code)]
pub(crate) const E_ERROR: u32 = 1;
pub(crate) const E_ITS_ME: u32 = 2;

pub(crate) struct CodingStateMachine {
    model: &'static SmModel,
    current_state: u32,
    current_char_len: u32,
}

impl CodingStateMachine {
    pub(crate) fn new(model: &'static SmModel) -> Self {
        CodingStateMachine {
            model,
            current_state: E_START,
            current_char_len: 0,
        }
    }

    /// Feed one byte, returning the new state. When the previous state was
    /// `eStart`, the character byte length for this character's class is
    /// latched.
    pub(crate) fn next_state(&mut self, b: u8) -> u32 {
        let byte_cls = self.model.cls[b as usize] as u32;
        if self.current_state == E_START {
            self.current_char_len = self.model.char_len[byte_cls as usize] as u32;
        }
        self.current_state = self.model.st
            [(self.current_state * self.model.class_factor + byte_cls) as usize]
            as u32;
        self.current_state
    }

    pub(crate) fn current_char_len(&self) -> u32 {
        self.current_char_len
    }

    pub(crate) fn reset(&mut self) {
        self.current_state = E_START;
    }

    #[allow(dead_code)]
    pub(crate) fn model(&self) -> &'static SmModel {
        self.model
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::sm::UTF8_SM_MODEL;

    #[test]
    fn utf8_valid_sequence_transitions() {
        let mut sm = CodingStateMachine::new(&UTF8_SM_MODEL);
        // "é" = C3 A9: lead class 6 → intermediate, continuation → eStart.
        assert_ne!(sm.next_state(0xC3), E_ITS_ME);
        assert_eq!(sm.next_state(0xA9), E_START);
        assert_eq!(sm.current_char_len(), 2);
        // A lone continuation byte from eStart errors.
        assert_eq!(sm.next_state(0x80), E_ERROR);
    }
}
