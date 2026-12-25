//! Escape-sequence charset prober (port of `nsEscCharSetProber`): HZ,
//! ISO-2022-CN, ISO-2022-JP and ISO-2022-KR state machines. Any machine
//! reaching `eItsMe` wins immediately with confidence 0.99.
//! Machines whose encodings the hint filter denies are never run.

use crate::data::sm::{HZSM_MODEL, ISO2022_CNSM_MODEL, ISO2022_JPSM_MODEL, ISO2022_KRSM_MODEL};
use crate::encoding::N_ENCODINGS;
use crate::modern::Method;
use crate::prober::Candidate;
use crate::prober::ProbingState;
use crate::sm::{CodingStateMachine, E_ITS_ME};
use alloc::vec;
use alloc::vec::Vec;

/// Machines in upstream slot order; detection runs them in reverse order
/// (ISO-2022-KR first), exactly like upstream.
const MACHINES: [(&crate::data::sm::SmModel, &str, &str); 4] = [
    (&HZSM_MODEL, "HZ-GB-2312", "zh"),
    (&ISO2022_CNSM_MODEL, "ISO-2022-CN", "zh"),
    (&ISO2022_JPSM_MODEL, "ISO-2022-JP", "ja"),
    (&ISO2022_KRSM_MODEL, "ISO-2022-KR", "ko"),
];

pub(crate) struct EscCharsetProber {
    machines: Vec<CodingStateMachine>,
    /// Whether each machine may run, aligned with `MACHINES` (the
    /// hint filter's mask resolved per machine encoding). Denied
    /// machines never see a byte — the ISO-2022-JP policy and the
    /// general encoding filter land here. Configuration, not state:
    /// survives resets.
    machine_active: [bool; 4],
    state: ProbingState,
    detected: Option<usize>,
}

impl EscCharsetProber {
    /// The unfiltered construction (compat default: every encoding
    /// allowed — equivalent to `new_filtered` with the all-true mask).
    /// Production paths always pass an explicit mask; the unfiltered
    /// form is the test/oracle baseline.
    #[cfg(test)]
    pub(crate) fn new() -> Self {
        EscCharsetProber::new_filtered(&[true; N_ENCODINGS])
    }

    /// Constructs the prober with the hint filter applied: a
    /// machine whose encoding is masked out starts inactive and is
    /// never fed.
    pub(crate) fn new_filtered(allowed: &[bool; N_ENCODINGS]) -> Self {
        let machine_active = MACHINES.map(|(_, name, _)| {
            crate::Encoding::from_name(name)
                .map(|e| allowed[e as usize])
                .unwrap_or(true)
        });
        EscCharsetProber {
            machines: MACHINES
                .iter()
                .map(|(m, _, _)| CodingStateMachine::new(m))
                .collect(),
            machine_active,
            state: ProbingState::Detecting,
            detected: None,
        }
    }

    pub(crate) fn handle_data(&mut self, buf: &[u8]) -> ProbingState {
        for &b in buf {
            if self.state != ProbingState::Detecting {
                break;
            }
            // Reverse order over the machines.
            for j in (0..self.machines.len()).rev() {
                if !self.machine_active[j] {
                    continue;
                }
                let st = self.machines[j].next_state(b);
                if st == E_ITS_ME {
                    self.state = ProbingState::FoundIt;
                    self.detected = Some(j);
                    return self.state;
                }
            }
        }
        self.state
    }

    #[allow(dead_code)]
    pub(crate) fn state(&self) -> ProbingState {
        self.state
    }

    pub(crate) fn reset(&mut self) {
        for m in &mut self.machines {
            m.reset();
        }
        self.state = ProbingState::Detecting;
        self.detected = None;
    }

    pub(crate) fn candidates(&self) -> Vec<Candidate> {
        match self.detected {
            Some(i) => vec![Candidate {
                encoding: MACHINES[i].1,
                language: Some(MACHINES[i].2),
                confidence: 0.99,
                method: Method::Statistical,
            }],
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso2022jp_escape_wins() {
        let mut p = EscCharsetProber::new();
        // ESC ( J — the ISO-2022-JP escape for roman.
        let st = p.handle_data(b"\x1b(J");
        assert_eq!(st, ProbingState::FoundIt);
        assert_eq!(p.candidates()[0].encoding, "ISO-2022-JP");
    }

    #[test]
    fn denied_machine_never_runs() {
        // Instrumentation: the ISO-2022-JP policy (and the general
        // filter) land at construction — a denied machine must be
        // marked inactive and must never fire on its own escape.
        let mut mask = [true; crate::encoding::N_ENCODINGS];
        mask[crate::Encoding::Iso2022Jp as usize] = false;
        let mut p = EscCharsetProber::new_filtered(&mask);
        assert!(!p.machine_active[2]); // ISO-2022-JP slot
        assert_eq!(p.handle_data(b"\x1b(J"), ProbingState::Detecting);
        assert!(p.candidates().is_empty());
        // The other machines still run: the ISO-2022-KR designator
        // (ESC $ ) C) still fires.
        let mut p2 = EscCharsetProber::new_filtered(&mask);
        assert_eq!(p2.handle_data(b"\x1b$)C"), ProbingState::FoundIt);
        assert_eq!(p2.candidates()[0].encoding, "ISO-2022-KR");
    }
}
