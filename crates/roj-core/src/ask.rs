//! The questions a command may put to the person while it runs. The program answers them
//! on a terminal; where no terminal can ask, or the question cannot be shown, every answer is
//! no, so nothing waits.

pub trait Ask {
    /// Whether to go on, once the person has read `summary`.
    fn confirm(&mut self, summary: &str, question: &str) -> bool;
    /// Which of `options` the person picks for `question`; `None` leaves it open.
    fn choose(&mut self, question: &str, options: &[String]) -> Option<usize>;
}
