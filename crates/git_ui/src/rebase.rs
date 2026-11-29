use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RebaseAction {
    Pick,
    Reword,
    Squash,
    Fixup,
    Drop,
}

impl RebaseAction {
    pub fn git_verb(self) -> &'static str {
        match self {
            Self::Pick => "pick",
            Self::Reword => "reword",
            Self::Squash => "squash",
            Self::Fixup => "fixup",
            Self::Drop => "drop",
        }
    }

    pub fn badge_hex(self) -> &'static str {
        match self {
            Self::Pick => "#10b981",
            Self::Reword => "#f59e0b",
            Self::Squash => "#c084fc",
            Self::Fixup => "#f97316",
            Self::Drop => "#ef4444",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebaseStep {
    pub sha: String,
    pub subject: String,
    pub action: RebaseAction,
    pub new_message: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct InteractiveRebasePlan {
    pub base_sha: String,
    pub steps: Vec<RebaseStep>,
}

impl InteractiveRebasePlan {
    pub fn move_step(&mut self, from: usize, to: usize) {
        if from < self.steps.len() && to < self.steps.len() && from != to {
            let item = self.steps.remove(from);
            self.steps.insert(to, item);
        }
    }

    pub fn set_action(&mut self, idx: usize, action: RebaseAction, new_msg: Option<String>) {
        if let Some(step) = self.steps.get_mut(idx) {
            step.action = action;
            step.new_message = new_msg;
        }
    }

    pub fn render_todo_script(&self) -> String {
        let mut out = String::new();
        for s in &self.steps {
            let msg = s.new_message.as_deref().unwrap_or(&s.subject);
            out.push_str(&format!("{} {} {}\n", s.action.git_verb(), s.sha, msg));
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StashItem {
    pub index: usize,
    pub message: String,
}
