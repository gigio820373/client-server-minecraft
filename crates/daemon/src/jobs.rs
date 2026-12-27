//! Long operations run detached from the connection that asked for them.

use anyhow::{Context, Result};
use cairn_protocol::rpc::{Job, JobState};
use std::{collections::HashMap, sync::Mutex};
use tokio::task::AbortHandle;

/// Finished jobs kept for late `job.get` calls.
const HISTORY: usize = 100;

#[derive(Default)]
pub struct Jobs(Mutex<Table>);

#[derive(Default)]
struct Table {
    last: u64,
    jobs: HashMap<u64, (Job, Cancel)>,
}

/// How a running job can be stopped.
enum Cancel {
    Never,
    Abort(AbortHandle),
    /// The job asks `is_running` between one piece of work and the next.
    Asks,
}

impl Jobs {
    pub fn add(&self, title: &str) -> u64 {
        let mut table = self.0.lock().unwrap();
        table.last += 1;
        let id = table.last;
        table.jobs.retain(|k, (job, _)| job.state == JobState::Running || *k + HISTORY as u64 > id);
        let job = Job {
            job_id: id,
            title: title.into(),
            started_at: crate::snapshots::now(),
            ended_at: None,
            can_cancel: false,
            state: JobState::Running,
            stage: "queued".into(),
            done: 0,
            total: None,
            result: None,
            error: None,
        };
        table.jobs.insert(id, (job, Cancel::Never));
        id
    }

    pub fn any_running(&self) -> bool {
        self.0.lock().unwrap().jobs.values().any(|(job, _)| job.state == JobState::Running)
    }

    pub fn is_running(&self, id: u64) -> bool {
        self.0.lock().unwrap().jobs.get(&id).is_some_and(|(job, _)| job.state == JobState::Running)
    }

    /// Newest first.
    pub fn list(&self) -> Vec<Job> {
        let mut all: Vec<Job> = self.0.lock().unwrap().jobs.values().map(|(job, _)| job.clone()).collect();
        all.sort_by_key(|job| std::cmp::Reverse(job.job_id));
        all
    }

    fn set_cancel(&self, id: u64, cancel: Cancel) {
        if let Some(entry) = self.0.lock().unwrap().jobs.get_mut(&id) {
            entry.0.can_cancel = !matches!(cancel, Cancel::Never);
            entry.1 = cancel;
        }
    }

    pub fn attach(&self, id: u64, handle: AbortHandle) {
        self.set_cancel(id, Cancel::Abort(handle));
    }

    /// For work on threads, which cannot be aborted from outside.
    pub fn will_ask(&self, id: u64) {
        self.set_cancel(id, Cancel::Asks);
    }

    /// From here on the job must reach its end.
    pub fn no_way_back(&self, id: u64) {
        self.set_cancel(id, Cancel::Never);
    }

    /// Applies `change` unless the job already ended. Returns the new snapshot
    /// when the stage, state or whole percentage moved.
    pub fn update(&self, id: u64, change: impl FnOnce(&mut Job)) -> Option<Job> {
        let mut table = self.0.lock().unwrap();
        let (job, _) = table.jobs.get_mut(&id)?;
        if job.state != JobState::Running {
            return None;
        }
        let key = |j: &Job| (j.state, j.stage.clone(), j.total.map(|t| j.done * 100 / t.max(1)));
        let before = key(job);
        change(job);
        if job.state != JobState::Running {
            job.ended_at = Some(crate::snapshots::now());
            job.can_cancel = false;
        }
        (key(job) != before).then(|| job.clone())
    }

    pub fn get(&self, id: u64) -> Result<Job> {
        Ok(self.0.lock().unwrap().jobs.get(&id).context("no such job")?.0.clone())
    }

    /// Cancels every job that can stop by itself, before the program ends.
    pub fn cancel_all_asking(&self) {
        let mut table = self.0.lock().unwrap();
        for (job, cancel) in table.jobs.values_mut() {
            if job.state == JobState::Running && matches!(cancel, Cancel::Asks) {
                job.state = JobState::Cancelled;
                job.ended_at = Some(crate::snapshots::now());
                job.can_cancel = false;
            }
        }
    }

    /// Marks the job as cancelled and returns what must be aborted, if anything.
    /// A job that already finished keeps its outcome.
    pub fn cancel(&self, id: u64) -> Result<(Option<Job>, Option<AbortHandle>)> {
        let handle = match &self.0.lock().unwrap().jobs.get(&id).context("no such job")?.1 {
            Cancel::Never => anyhow::bail!("this job cannot be cancelled"),
            Cancel::Abort(handle) => Some(handle.clone()),
            Cancel::Asks => None,
        };
        Ok((self.update(id, |job| job.state = JobState::Cancelled), handle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_some_jobs_can_be_cancelled() {
        let jobs = Jobs::default();
        let id = jobs.add("copia");
        assert!(jobs.cancel(id).is_err() && jobs.is_running(id));
        jobs.will_ask(id);
        assert!(jobs.get(id).unwrap().can_cancel);
        let (changed, handle) = jobs.cancel(id).unwrap();
        assert!(changed.is_some() && handle.is_none() && !jobs.is_running(id));
        // The worker notices later: its own outcome no longer counts.
        assert!(jobs.update(id, |job| job.state = JobState::Failed).is_none());
        assert_eq!(jobs.get(id).unwrap().state, JobState::Cancelled);
        let (copy, restore) = (jobs.add("copia"), jobs.add("ripristino"));
        jobs.will_ask(copy);
        jobs.cancel_all_asking();
        assert!(!jobs.is_running(copy) && jobs.is_running(restore));
        let last = jobs.add("altra");
        assert_eq!(jobs.list().iter().map(|j| j.job_id).collect::<Vec<_>>(), [last, restore, copy, id]);
    }
}
