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
    jobs: HashMap<u64, (Job, Option<AbortHandle>)>,
}

impl Jobs {
    pub fn add(&self) -> u64 {
        let mut table = self.0.lock().unwrap();
        table.last += 1;
        let id = table.last;
        table.jobs.retain(|k, (job, _)| job.state == JobState::Running || *k + HISTORY as u64 > id);
        let job = Job {
            job_id: id,
            state: JobState::Running,
            stage: "queued".into(),
            done: 0,
            total: None,
            result: None,
            error: None,
        };
        table.jobs.insert(id, (job, None));
        id
    }

    pub fn any_running(&self) -> bool {
        self.0.lock().unwrap().jobs.values().any(|(job, _)| job.state == JobState::Running)
    }

    pub fn attach(&self, id: u64, handle: AbortHandle) {
        if let Some(entry) = self.0.lock().unwrap().jobs.get_mut(&id) {
            entry.1 = Some(handle);
        }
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
        (key(job) != before).then(|| job.clone())
    }

    pub fn get(&self, id: u64) -> Result<Job> {
        Ok(self.0.lock().unwrap().jobs.get(&id).context("no such job")?.0.clone())
    }

    pub fn abort_handle(&self, id: u64) -> Option<AbortHandle> {
        self.0.lock().unwrap().jobs.get(&id)?.1.clone()
    }
}
