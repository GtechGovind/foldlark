//! One transfer in the panel.

use std::rc::Rc;

use backend_core::items::ItemPath;
use backend_engine::sharing::{Device, Known, Met, Request, Step};
use gpui::Task;

pub struct Work {
    pub id: usize,
    pub what: What,
    pub state: State,
    /// Both screens show it.
    pub code: String,
    pub met: Met,
    /// The user has just remembered the device.
    pub is_remembered: bool,
    /// Dropping it stops what we send.
    pub _reader: Task<()>,
}

pub enum What {
    Send { device: Device, items: Rc<[ItemPath]> },
    Receive { request: Request, from_page: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The user has to say yes or no.
    Asking,
    Running(Step),
}

impl Work {
    pub fn is_running(&self) -> bool {
        matches!(self.state, State::Running(Step::Waiting { .. } | Step::Moving { .. }))
    }

    /// The device, when the user can remember it now. Before the end nobody knows that it went well.
    pub fn to_remember(&self) -> Option<&Known> {
        match (&self.met, &self.state) {
            (Met::New(device), State::Running(Step::Done { .. })) if !self.is_remembered => Some(device),
            _ => None,
        }
    }

    pub fn request(&self) -> Option<u64> {
        match &self.what {
            What::Receive { request, .. } => Some(request.id),
            What::Send { .. } => None,
        }
    }

    /// Whether it needs that others can see this PC.
    pub fn needs_nearby(&self) -> bool {
        matches!(self.what, What::Receive { from_page: false, .. })
            && (self.is_running() || self.state == State::Asking)
    }

    pub fn part(&self) -> f32 {
        match &self.state {
            State::Running(step) => part(step),
            State::Asking => 0.,
        }
    }
}

/// How far it is, from 0 to 1.
pub fn part(step: &Step) -> f32 {
    match step {
        Step::Waiting { .. } | Step::Failed(_) => 0.,
        Step::Moving { total: 0, .. } | Step::Done { .. } => 1.,
        Step::Moving { done, total } => (*done as f64 / *total as f64).min(1.) as f32,
    }
}
