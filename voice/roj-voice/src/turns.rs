//! Which answers may be spoken. A turn is open from a request sent until its result, and
//! also whenever Claude Code sends answer text or a permission prompt.
//! Interrupting an open turn with the wake word keeps that turn's answer silent.
//! One flag, not a count: Claude Code may fold a queued message into the running turn,
//! so a count could stay above zero and silence every later answer.

#[derive(Default)]
pub struct Turns {
    open: bool,
    silenced: bool,
}

impl Turns {
    pub fn asked(&mut self) {
        self.open = true;
    }

    /// Claude Code sent text or a permission prompt: an answer is under way, so a wake interrupts it.
    pub fn answering(&mut self) {
        self.open = true;
    }

    pub fn interrupted(&mut self) {
        self.silenced = self.open;
    }

    pub fn may_speak(&self) -> bool {
        !self.silenced
    }

    /// The result arrived; returns whether its answer may be spoken.
    pub fn finished(&mut self) -> bool {
        self.open = false;
        !std::mem::take(&mut self.silenced)
    }
}

#[cfg(test)]
mod tests {
    use super::Turns;

    // Intent: saying the wake word again stops the speech and the rest of that answer (docs/voice.md, Use step 1).
    #[test]
    fn an_interrupted_answer_stays_silent_and_the_next_is_spoken() {
        let mut t = Turns::default();
        t.asked();
        t.interrupted();
        assert!(!t.may_speak());
        t.asked(); // the new request, queued behind the open turn
        assert!(!t.finished());
        assert!(t.may_speak());
        assert!(t.finished());
    }

    // Intent: a folded-in queued request must not silence the session (a result must close the turn so the next wake is not silenced).
    #[test]
    fn a_wake_with_no_open_turn_silences_nothing_and_a_fold_costs_one_answer() {
        let mut t = Turns::default();
        t.interrupted();
        assert!(t.may_speak());
        t.asked();
        t.interrupted();
        t.asked();
        t.asked(); // two requests, but one result: the second was folded in
        assert!(!t.finished());
        t.asked();
        assert!(t.finished(), "the next answer is spoken again");
    }

    // Intent: a wake after a fold's result silences nothing it should not, and the next answer is spoken.
    #[test]
    fn a_wake_after_a_result_does_not_silence_the_next_answer() {
        let mut t = Turns::default();
        t.asked();
        t.asked(); // folded in: one result for two requests
        assert!(t.finished());
        t.interrupted();
        t.asked();
        assert!(t.may_speak(), "nothing was running at the wake");
        assert!(t.finished());
    }

    // Intent: every answer can be interrupted, including the one asked during an interrupted turn.
    #[test]
    fn the_answer_to_a_request_asked_during_an_interrupted_turn_can_be_interrupted() {
        let mut t = Turns::default();
        t.asked();
        t.interrupted();
        t.asked();
        assert!(!t.finished(), "the interrupted answer stays silent");
        t.answering(); // the queued request's answer starts
        t.interrupted();
        assert!(!t.may_speak());
        assert!(!t.finished());
    }

    // Intent: saying the wake word stops the rest of the running answer, and a later answer is spoken (docs/voice.md, Use step 1).
    #[test]
    fn in_every_order_of_eight_events_a_wake_silences_only_the_answer_then_running() {
        #[derive(Clone, Copy, Debug)]
        enum E {
            Ask,
            Answer,
            Wake,
            Result,
        }
        const EVENTS: [E; 4] = [E::Ask, E::Answer, E::Wake, E::Result];
        for n in 0..4usize.pow(8) {
            let order: Vec<E> = (0..8).map(|i| EVENTS[n / 4usize.pow(i) % 4]).collect();
            let mut turns = Turns::default();
            for (i, event) in order.iter().enumerate() {
                // The turn under way: what happened since the last result.
                let since = order[..i]
                    .iter()
                    .rposition(|e| matches!(e, E::Result))
                    .map_or(0, |r| r + 1);
                let started = order[since..i]
                    .iter()
                    .position(|e| matches!(e, E::Ask | E::Answer));
                let cut = started
                    .is_some_and(|s| order[since + s..i].iter().any(|e| matches!(e, E::Wake)));
                assert_eq!(turns.may_speak(), !cut, "before event {i} of {order:?}");
                match event {
                    E::Ask => turns.asked(),
                    E::Answer => turns.answering(),
                    E::Wake => turns.interrupted(),
                    E::Result => {
                        assert_eq!(turns.finished(), !cut, "event {i} of {order:?}");
                    }
                }
            }
        }
    }
}
