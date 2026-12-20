use alloc::sync::Arc;
use core::ops::Deref;
use core::sync::atomic::{AtomicIsize, Ordering};

use linked_list_r4l::{GetLinks, Links, List};

use crate::BaseScheduler;

/// A task wrapper for the [`RRScheduler`].
///
/// It add a time slice counter to use in round-robin scheduling.
pub struct RRTask<T, const MAX_TIME_SLICE: usize> {
    inner: T,
    time_slice: AtomicIsize,
    links: Links<Self>,
}

impl<T, const S: usize> RRTask<T, S> {
    /// Creates a new [`RRTask`] from the inner task struct.
    pub const fn new(inner: T) -> Self {
        Self {
            inner,
            time_slice: AtomicIsize::new(S as isize),
            links: Links::new(),
        }
    }

    /// Snapshot of remaining ticks. Non-positive means due for renewal.
    pub fn time_slice(&self) -> isize {
        self.time_slice.load(Ordering::Acquire)
    }

    fn reset_time_slice(&self) {
        self.time_slice.store(S as isize, Ordering::Release);
    }

    /// Returns a reference to the inner task struct.
    pub const fn inner(&self) -> &T {
        &self.inner
    }
}

impl<T, const MAX_TIME_SLICE: usize> GetLinks for RRTask<T, MAX_TIME_SLICE> {
    type EntryType = Self;

    fn get_links(data: &Self::EntryType) -> &Links<Self::EntryType> {
        &data.links
    }
}

impl<T, const S: usize> Deref for RRTask<T, S> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

/// A simple [Round-Robin] (RR) preemptive scheduler.
///
/// It's very similar to the [`FifoScheduler`], but every task has a time slice
/// counter that is decremented each time a timer tick occurs. When the current
/// task's time slice counter reaches zero, the task is preempted and needs to
/// be rescheduled.
///
/// It internally uses a linked list as the ready queue.
///
/// [Round-Robin]: https://en.wikipedia.org/wiki/Round-robin_scheduling
/// [`FifoScheduler`]: crate::FifoScheduler
pub struct RRScheduler<T, const MAX_TIME_SLICE: usize> {
    ready_queue: List<Arc<RRTask<T, MAX_TIME_SLICE>>>,
}

impl<T, const S: usize> RRScheduler<T, S> {
    /// Creates a new empty [`RRScheduler`].
    pub const fn new() -> Self {
        Self {
            ready_queue: List::new(),
        }
    }
    /// get the name of scheduler
    pub fn scheduler_name() -> &'static str {
        "Round-robin"
    }
}

impl<T, const S: usize> BaseScheduler for RRScheduler<T, S> {
    type SchedItem = Arc<RRTask<T, S>>;

    fn init(&mut self) {}

    fn add_task(&mut self, task: Self::SchedItem) {
        self.ready_queue.push_back(task);
    }

    fn remove_task(&mut self, task: &Self::SchedItem) -> Option<Self::SchedItem> {
        unsafe { self.ready_queue.remove(task) }
    }

    fn pick_next_task(&mut self) -> Option<Self::SchedItem> {
        self.ready_queue.pop_front()
    }

    fn put_prev_task(&mut self, prev: Self::SchedItem, preempt: bool) {
        if prev.time_slice() > 0 && preempt {
            self.ready_queue.push_front(prev)
        } else {
            prev.reset_time_slice();
            self.ready_queue.push_back(prev)
        }
    }

    fn task_tick(&mut self, current: &Self::SchedItem) -> bool {
        let old_slice = current.time_slice.fetch_sub(1, Ordering::Release);
        old_slice <= 1
    }

    fn set_priority(&mut self, _task: &Self::SchedItem, _prio: isize) -> bool {
        false
    }
}

impl<T, const S: usize> Default for RRScheduler<T, S> {
    fn default() -> Self {
        Self::new()
    }
}

/// Round robin with a shared tick budget B per round. Each fresh dispatch
/// gets ceil(B / runnable_tasks) ticks, with at least one tick per task.
/// Early preemption preserves the remaining slice, as in fixed RR.
pub struct DynamicRRScheduler<T, const B: usize> {
    rr: RRScheduler<T, B>,
    queued: usize,
}

impl<T, const B: usize> DynamicRRScheduler<T, B> {
    /// Returns the name used in ArceOS scheduler diagnostics.
    pub const fn scheduler_name() -> &'static str {
        "Dynamic RR"
    }

    /// Creates a scheduler with a positive budget that fits in an isize.
    pub const fn new() -> Self {
        assert!(B > 0 && B <= isize::MAX as usize);
        Self {
            rr: RRScheduler::new(),
            queued: 0,
        }
    }
}

impl<T, const B: usize> Default for DynamicRRScheduler<T, B> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const B: usize> BaseScheduler for DynamicRRScheduler<T, B> {
    type SchedItem = Arc<RRTask<T, B>>;

    fn init(&mut self) {
        self.rr.init();
    }

    fn add_task(&mut self, task: Self::SchedItem) {
        // Zero marks a fresh turn. Decide its length only at dispatch.
        task.time_slice.store(0, Ordering::Release);
        self.rr.add_task(task);
        self.queued += 1;
    }

    fn remove_task(&mut self, task: &Self::SchedItem) -> Option<Self::SchedItem> {
        let removed = self.rr.remove_task(task)?;
        self.queued -= 1;
        Some(removed)
    }

    fn pick_next_task(&mut self) -> Option<Self::SchedItem> {
        let next = self.rr.pick_next_task()?;
        if next.time_slice() <= 0 {
            let slice = B.div_ceil(self.queued);
            next.time_slice.store(slice as isize, Ordering::Release);
        }
        self.queued -= 1;
        Some(next)
    }

    fn put_prev_task(&mut self, prev: Self::SchedItem, preempt: bool) {
        if preempt && prev.time_slice() > 0 {
            self.rr.put_prev_task(prev, true);
            self.queued += 1;
        } else {
            self.add_task(prev);
        }
    }

    fn task_tick(&mut self, current: &Self::SchedItem) -> bool {
        self.rr.task_tick(current)
    }

    fn set_priority(&mut self, task: &Self::SchedItem, prio: isize) -> bool {
        self.rr.set_priority(task, prio)
    }
}
