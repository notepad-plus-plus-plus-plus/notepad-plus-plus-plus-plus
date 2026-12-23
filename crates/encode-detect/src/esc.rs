//! Escape-sequence charset prober (port of `nsEscCharSetProber`): HZ,
//! ISO-2022-CN, ISO-2022-JP and ISO-2022-KR state machines. Any machine
//! reaching `eItsMe` wins immediately with confidence 0.99.

use crate::data::sm::{HZSM_MODEL, ISO2022_CNSM_MODEL, ISO2022_JPSM_MODEL, ISO2022_KRSM_MODEL};
use crate::modern::Method;
use crate::prober::Candidate;
use crate::prober::ProbingState;
use crate::sm::{CodingStateMachine, E_ITS_ME};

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
    state: ProbingState,
    detected: Option<usize>,
}

impl EscCharsetProber {
    pub(crate) fn new() -> Self {
        EscCharsetProber {
            machines: MACHINES
                .iter()
                .map(|(m, _, _)| CodingStateMachine::new(m))
                .collect(),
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
}
