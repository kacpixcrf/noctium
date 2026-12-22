use chrono::Local;
use onyxium::GameLog;
use crate::state::{LogLine, LogRun};

#[derive(Default)]
pub struct GameLogs {
    runs: Vec<LogRun>,
    selected_run_id: Option<String>,
    next_line_id: u64,
}

impl GameLogs {
    pub fn append(&mut self, event: GameLog, profile_name: String) {
        if !self.runs.iter().any(|run| run.run_id == event.run_id) {
            if self.selected_run_id.is_none() {
                self.selected_run_id = Some(event.run_id.clone());
            }
            self.runs.insert(
                0,
                LogRun {
                    run_id: event.run_id.clone(),
                    profile_name,
                    started_at: Local::now().format("%H:%M:%S").to_string(),
                    lines: Vec::new(),
                },
            );
        }
        if let Some(run) = self.runs.iter_mut().find(|run| run.run_id == event.run_id) {
            self.next_line_id += 1;
            run.lines.push(LogLine {
                id: self.next_line_id,
                stream: event.stream,
                line: event.line,
            });
        }
    }

    pub fn runs(&self) -> &[LogRun] {
        &self.runs
    }

    pub fn selected_run(&self) -> Option<&LogRun> {
        let target = self.selected_run_id.as_deref();
        self.runs
            .iter()
            .find(|run| Some(run.run_id.as_str()) == target)
            .or_else(|| self.runs.first())
    }

    pub fn select_run(&mut self, run_id: &str) {
        self.selected_run_id = Some(run_id.to_string());
    }

    pub fn remove_run(&mut self, run_id: &str) -> bool {
        let before = self.runs.len();
        self.runs.retain(|run| run.run_id != run_id);
        if self.runs.len() == before {
            return false;
        }
        if self.selected_run_id.as_deref() == Some(run_id) {
            self.selected_run_id = self.runs.first().map(|run| run.run_id.clone());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use onyxium::{GameLog, LogStream};
    use super::GameLogs;

    fn log_event(run_id: &str, line: &str) -> GameLog {
        GameLog {
            run_id: run_id.to_string(),
            profile_id: "profile".to_string(),
            stream: LogStream::Stdout,
            line: line.to_string(),
        }
    }

    #[test]
    fn removes_runs_and_updates_selection() {
        let mut logs = GameLogs::default();
        logs.append(log_event("run-1", "first"), "One".to_string());
        logs.append(log_event("run-2", "second"), "Two".to_string());
        assert_eq!(logs.selected_run().map(|run| run.run_id.as_str()), Some("run-1"));

        assert!(!logs.remove_run("missing"));
        assert!(logs.remove_run("run-1"));
        assert_eq!(logs.runs().len(), 1);
        assert_eq!(logs.selected_run().map(|run| run.run_id.as_str()), Some("run-2"));

        assert!(logs.remove_run("run-2"));
        assert!(logs.runs().is_empty());
        assert!(logs.selected_run().is_none());
    }
}
