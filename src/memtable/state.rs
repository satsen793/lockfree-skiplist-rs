/// Memtable state machine
///
/// States: ACTIVE -> ROTATING -> FLUSHING -> FLUSHED

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemTableState {
    Active,
    Rotating,
    Flushing,
    Flushed,
}

impl MemTableState {
    pub fn is_active(&self) -> bool {
        *self == MemTableState::Active
    }

    pub fn is_accepting_writes(&self) -> bool {
        matches!(self, MemTableState::Active | MemTableState::Rotating)
    }

    pub fn can_transition_to(&self, next: MemTableState) -> bool {
        matches!(
            (*self, next),
            (MemTableState::Active, MemTableState::Rotating)
                | (MemTableState::Rotating, MemTableState::Flushing)
                | (MemTableState::Flushing, MemTableState::Flushed)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memtable_state_transitions() {
        assert!(MemTableState::Active.can_transition_to(MemTableState::Rotating));
        assert!(!MemTableState::Active.can_transition_to(MemTableState::Flushed));
        assert!(MemTableState::Rotating.can_transition_to(MemTableState::Flushing));
    }

    #[test]
    fn test_accepting_writes() {
        assert!(MemTableState::Active.is_accepting_writes());
        assert!(MemTableState::Rotating.is_accepting_writes());
        assert!(!MemTableState::Flushing.is_accepting_writes());
        assert!(!MemTableState::Flushed.is_accepting_writes());
    }
}
