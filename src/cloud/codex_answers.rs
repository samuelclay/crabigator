//! Tracks answered pages of Codex's synchronous `request_user_input` dialog.
//!
//! Codex moves the cursor back to your chosen row when you page left, and
//! updates the `(N unanswered)` counter in the header, without drawing a
//! separate checkmark on the option row. Tracking answers as they are picked
//! (and clearing them if moving the cursor bumps the unanswered count back up)
//! lets remote clients highlight the previously chosen answer just like
//! Claude, opencode, Grok, and Antigravity.

use std::collections::BTreeMap;

use super::events::shown_question;
use crate::parsers::question_prompt::ReviewAnswer;
use crate::parsers::QuestionScreen;
use crate::platforms::Question;

#[derive(Debug, Default)]
pub struct CodexSyncAnswers {
    dialog: Vec<String>,
    /// 0-based question index -> 1-based chosen row number.
    answered: BTreeMap<usize, u32>,
    /// Last seen `(page_index, unanswered_count, cursor_row)`.
    last_page: Option<(usize, usize, Option<u32>)>,
    /// Digit or Enter pressed while sitting on `page_index`.
    pending_pick: Option<(usize, u32)>,
}

impl CodexSyncAnswers {
    pub fn see(
        &mut self,
        questions: &[Question],
        screen: Option<&QuestionScreen>,
        unanswered: Option<usize>,
    ) {
        let dialog: Vec<String> = questions.iter().map(|q| q.question.clone()).collect();
        if dialog != self.dialog {
            *self = Self {
                dialog,
                ..Self::default()
            };
        }
        let Some(screen) = screen else {
            self.last_page = None;
            self.pending_pick = None;
            return;
        };
        match screen {
            QuestionScreen::Review { .. } => {
                if let Some((page, row)) = self.pending_pick.take() {
                    self.answered.insert(page, row);
                }
                self.last_page = None;
            }
            QuestionScreen::Page { rows, .. } => {
                let Some(page) = shown_question(questions, Some(screen)) else {
                    return;
                };
                let Some(unanswered) = unanswered else {
                    return;
                };
                let cursor = rows.iter().find(|r| r.cursor).map(|r| r.number);
                if let Some((prev_page, prev_unanswered, prev_cursor)) = self.last_page {
                    if unanswered < prev_unanswered {
                        let row = self
                            .pending_pick
                            .filter(|(p, _)| *p == prev_page)
                            .map(|(_, r)| r)
                            .or(prev_cursor);
                        if let Some(row) = row {
                            self.answered.insert(prev_page, row);
                        }
                        self.pending_pick = None;
                    } else if unanswered > prev_unanswered && page == prev_page {
                        self.answered.remove(&page);
                        self.pending_pick = None;
                    } else if page != prev_page {
                        if let Some((p, row)) = self.pending_pick.take() {
                            if p == prev_page {
                                self.answered.insert(prev_page, row);
                            }
                        }
                    }
                }
                if unanswered == 0 {
                    if let Some(row) = cursor {
                        self.answered.insert(page, row);
                    }
                }
                self.last_page = Some((page, unanswered, cursor));
            }
        }
    }

    pub fn key(&mut self, bytes: &[u8]) {
        let Some((page, _, cursor)) = self.last_page else {
            return;
        };
        match bytes {
            [digit @ b'1'..=b'9'] => {
                self.pending_pick = Some((page, u32::from(digit - b'0')));
            }
            b"\r" | b"\n" => {
                if let Some(row) = cursor {
                    self.pending_pick = Some((page, row));
                }
            }
            b"\x1b[C" | b"\x1b[D" => {
                self.pending_pick = None;
            }
            _ => {}
        }
    }

    pub fn fill(&self, questions: &[Question], screen: &mut QuestionScreen) {
        match screen {
            QuestionScreen::Page { .. } => {
                let Some(page) = shown_question(questions, Some(screen)) else {
                    return;
                };
                let Some(&chosen) = self.answered.get(&page) else {
                    return;
                };
                if let QuestionScreen::Page { rows, .. } = screen {
                    let selected_row = rows
                        .iter()
                        .find(|r| r.cursor)
                        .map(|r| r.number)
                        .unwrap_or(chosen);
                    for row in rows.iter_mut() {
                        if row.number == selected_row {
                            row.checked = Some(true);
                        }
                    }
                }
            }
            QuestionScreen::Review { answers } => {
                if questions.is_empty() {
                    return;
                }
                let mut summary: Vec<ReviewAnswer> = questions
                    .iter()
                    .enumerate()
                    .map(|(i, q)| {
                        let answer = self
                            .answered
                            .get(&i)
                            .and_then(|&row| q.options.get(row.saturating_sub(1) as usize))
                            .map(|opt| opt.label.clone())
                            .unwrap_or_else(|| "(unanswered)".to_string());
                        ReviewAnswer {
                            question: q.question.clone(),
                            answer,
                        }
                    })
                    .collect();
                summary.append(answers);
                *answers = summary;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsers::question_prompt::codex_sync_unanswered;
    use crate::platforms::QuestionOption;

    fn questions() -> Vec<Question> {
        let q = |text: &str, opts: &[&str]| Question {
            question: text.to_string(),
            options: opts
                .iter()
                .map(|label| QuestionOption {
                    label: (*label).to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        vec![
            q("Which crust?", &["Thin", "Thick", "Stuffed"]),
            q("Which toppings?", &["Cheese", "Pepperoni"]),
            q("Which size?", &["Small", "Large"]),
        ]
    }

    #[test]
    fn marks_selected_row_when_paging_back_and_clears_when_cursor_unanswers() {
        let qs = questions();
        let mut tracker = CodexSyncAnswers::default();

        let q1_initial = "\
  Question 1/3 (3 unanswered)
  Which crust?
  › 1. Thin
    2. Thick
    3. Stuffed
  tab to add notes | enter to submit answer | ←/→ to navigate questions | esc to interrupt
";
        let q2_after = "\
  Question 2/3 (2 unanswered)
  Which toppings?
  › 1. Cheese
    2. Pepperoni
  tab to add notes | enter to submit answer | ←/→ to navigate questions | esc to interrupt
";
        let q1_back = "\
  Question 1/3 (2 unanswered)
  Which crust?
    1. Thin
  › 2. Thick
    3. Stuffed
  tab to add notes | enter to submit answer | ←/→ to navigate questions | esc to interrupt
";
        let q1_moved = "\
  Question 1/3 (3 unanswered)
  Which crust?
    1. Thin
    2. Thick
  › 3. Stuffed
  tab to add notes | enter to submit answer | ←/→ to navigate questions | esc to interrupt
";

        let s1 = QuestionScreen::parse(q1_initial).unwrap();
        tracker.see(&qs, Some(&s1), codex_sync_unanswered(q1_initial));
        tracker.key(b"2");

        let s2 = QuestionScreen::parse(q2_after).unwrap();
        tracker.see(&qs, Some(&s2), codex_sync_unanswered(q2_after));

        let mut back = QuestionScreen::parse(q1_back).unwrap();
        tracker.see(&qs, Some(&back), codex_sync_unanswered(q1_back));
        tracker.fill(&qs, &mut back);
        let QuestionScreen::Page { rows, .. } = &back else {
            panic!("expected page");
        };
        assert_eq!(rows[1].checked, Some(true));
        assert_eq!(rows[0].checked, None);

        let mut moved = QuestionScreen::parse(q1_moved).unwrap();
        tracker.see(&qs, Some(&moved), codex_sync_unanswered(q1_moved));
        tracker.fill(&qs, &mut moved);
        let QuestionScreen::Page { rows, .. } = &moved else {
            panic!("expected page");
        };
        assert!(rows.iter().all(|r| r.checked.is_none()));
    }
}
