//! The open report: one row per item, five statuses, and the exit code the CLIs use.
//!
//! The crate builds this as data. Each app turns it into its own dialog text, so the three apps show
//! the same statuses and the same reason codes.

use serde::{Deserialize, Serialize};

/// What became of one item when a file was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Shown and editable.
    Opened,
    /// Shown with less than the file had: a class read as generic, or a solid shown as an outline.
    Lowered,
    /// Carried untouched and not shown, per the keep rule. Not a loss.
    KeptNotShown,
    /// Not brought in at all. The only status that loses data.
    Skipped,
    /// Could not be kept for a technical reason; the app asks the user before writing.
    CouldNotKeep,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Opened => "opened",
            Status::Lowered => "lowered",
            Status::KeptNotShown => "kept_not_shown",
            Status::Skipped => "skipped",
            Status::CouldNotKeep => "could_not_keep",
        }
    }

    /// The wording of the on-screen summary line.
    pub fn label(self) -> &'static str {
        match self {
            Status::Opened => "Opened",
            Status::Lowered => "Lowered",
            Status::KeptNotShown => "Kept, not shown",
            Status::Skipped => "Skipped",
            Status::CouldNotKeep => "Could not keep",
        }
    }

    /// The order the dialog lists them in: the two that lose or risk something come first.
    pub fn order(self) -> u8 {
        match self {
            Status::Skipped => 0,
            Status::CouldNotKeep => 1,
            Status::Lowered => 2,
            Status::KeptNotShown => 3,
            Status::Opened => 4,
        }
    }
}

/// One row of the report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportEntry {
    pub item: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub class: String,
    pub status: Status,
    /// A short stable code the app turns into its own sentence, such as `step_not_readable`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Anything the app wants to add for the user, already in the user's language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// How many of each status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub opened: usize,
    pub lowered: usize,
    pub kept_not_shown: usize,
    pub skipped: usize,
    pub could_not_keep: usize,
}

impl Counts {
    pub fn total(&self) -> usize {
        self.opened + self.lowered + self.kept_not_shown + self.skipped + self.could_not_keep
    }

    /// True when everything opened fully: the app then shows no dialog.
    pub fn is_clean(&self) -> bool {
        self.total() == self.opened
    }
}

/// The report of one open.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OpenReport {
    pub entries: Vec<ReportEntry>,
}

impl OpenReport {
    pub fn new() -> OpenReport {
        OpenReport::default()
    }

    /// Adds a row and returns it, so a caller can fill in a detail afterwards.
    pub fn push(
        &mut self,
        item: &str,
        name: Option<&str>,
        class: &str,
        status: Status,
        reason: Option<&str>,
    ) -> &mut ReportEntry {
        self.entries.push(ReportEntry {
            item: item.to_string(),
            name: name.map(str::to_string),
            class: class.to_string(),
            status,
            reason: reason.map(str::to_string),
            detail: None,
        });
        self.entries.last_mut().expect("just pushed")
    }

    /// Sets the status of an item already in the report, keeping its reason unless one is given.
    pub fn mark(&mut self, item: &str, status: Status, reason: Option<&str>) -> bool {
        match self.entries.iter_mut().find(|e| e.item == item) {
            Some(entry) => {
                entry.status = status;
                if reason.is_some() {
                    entry.reason = reason.map(str::to_string);
                }
                true
            }
            None => false,
        }
    }

    pub fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for entry in &self.entries {
            match entry.status {
                Status::Opened => counts.opened += 1,
                Status::Lowered => counts.lowered += 1,
                Status::KeptNotShown => counts.kept_not_shown += 1,
                Status::Skipped => counts.skipped += 1,
                Status::CouldNotKeep => counts.could_not_keep += 1,
            }
        }
        counts
    }

    /// `Opened 12 · Lowered 2 · Kept, not shown 3 · Skipped 1`, with the zero counts left out.
    pub fn summary_line(&self) -> String {
        let counts = self.counts();
        let mut parts: Vec<String> = Vec::new();
        for (n, label) in [
            (counts.opened, Status::Opened.label()),
            (counts.lowered, Status::Lowered.label()),
            (counts.kept_not_shown, Status::KeptNotShown.label()),
            (counts.skipped, Status::Skipped.label()),
            (counts.could_not_keep, Status::CouldNotKeep.label()),
        ] {
            if n > 0 {
                parts.push(format!("{label} {n}"));
            }
        }
        if parts.is_empty() {
            "Opened 0".to_string()
        } else {
            parts.join(" · ")
        }
    }

    /// 4 when anything was skipped, so a script cannot miss a loss; 0 otherwise.
    pub const EXIT_SKIPPED: i32 = 4;

    pub fn exit_code(&self) -> i32 {
        if self.counts().skipped > 0 {
            Self::EXIT_SKIPPED
        } else {
            0
        }
    }

    /// The rows in the order the dialog shows them, and within a status in the order they were added.
    pub fn ordered(&self) -> Vec<&ReportEntry> {
        let mut rows: Vec<&ReportEntry> = self.entries.iter().collect();
        rows.sort_by_key(|e| e.status.order());
        rows
    }

    /// The same list as plain UTF-8 text, for `Copy report` and `Save report`.
    pub fn to_text(&self) -> String {
        let mut out = format!("{}\n", self.summary_line());
        for entry in self.ordered() {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\n",
                entry.status.label(),
                entry.item,
                entry.name.as_deref().unwrap_or(""),
                entry.class,
                entry.reason.as_deref().unwrap_or(""),
            ));
        }
        out
    }
}
